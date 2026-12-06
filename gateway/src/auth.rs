//! Client authentication (virtual-keys change, ADR-0006 extended).
//!
//! Two credential kinds are accepted:
//! - the master gateway key (`[auth].gateway_key`) — full access,
//!   identity name `master`;
//! - per-client virtual keys (`[[auth.client_keys]]`) — stored only as
//!   SHA-256 hashes (or `env:` references resolved at load), with an
//!   optional model allowlist and expiry.
//!
//! All comparisons are constant-time over SHA-256 digests. The
//! identity produced here is the single source that later Tahap 4
//! capabilities (rate limiting, budgets, audit) attach to; the Admin
//! API change can swap the backing store behind this module without
//! touching handlers.

use sha2::{Digest, Sha256};

use crate::config::Config;
use crate::util;

/// Role of an authenticated identity (tenancy-rbac change).
/// Ordering: Master > Admin > Member > Viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Role {
    Viewer,
    #[default]
    Member,
    Admin,
    Master,
}

impl Role {
    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "viewer" => Some(Role::Viewer),
            "member" => Some(Role::Member),
            "admin" => Some(Role::Admin),
            _ => None,
        }
    }
}

/// Authenticated client identity for one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientIdentity {
    pub name: String,
    /// None = unrestricted (master, or a key without allowlist).
    pub allowed_models: Option<Vec<String>>,
    pub is_master: bool,
    /// Source-IP allowlist entries (IP/CIDR strings); None = any source.
    pub allowed_ips: Option<Vec<String>>,
    /// Tenancy labels from the key entry (master: None/None).
    pub org: Option<String>,
    pub team: Option<String>,
    pub role: Role,
}

impl ClientIdentity {
    pub fn master() -> ClientIdentity {
        ClientIdentity {
            name: "master".to_string(),
            allowed_models: None,
            is_master: true,
            allowed_ips: None,
            org: None,
            team: None,
            role: Role::Master,
        }
    }

    /// Admin mutations (create/delete keys, pricing patch).
    pub fn can_admin_write(&self) -> bool {
        self.role >= Role::Admin
    }

    /// General admin reads (key list, audit).
    pub fn can_admin_read(&self) -> bool {
        self.role >= Role::Member
    }

    /// Usage/pricing reads (includes viewer).
    pub fn can_usage_read(&self) -> bool {
        self.role >= Role::Viewer
    }

    /// Whether this identity may use the given client-facing alias.
    /// Moderations without a model pass `None` and are always allowed.
    pub fn allows_model(&self, alias: Option<&str>) -> bool {
        match (&self.allowed_models, alias) {
            (None, _) => true,
            (Some(_), None) => true,
            (Some(list), Some(a)) => list.iter().any(|m| m == a),
        }
    }
}

/// Server-side console sessions (console-login): a random session
/// id maps to an identity name until it expires (24h) or is
/// destroyed at logout. The cookie only ever carries the random
/// id — never the gateway/client token itself.
#[derive(Debug, Default)]
pub struct SessionStore {
    entries: dashmap::DashMap<String, (String, std::time::Instant)>,
}

impl SessionStore {
    pub const TTL: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

    pub fn new() -> Self {
        Self::default()
    }

    /// Create a session for `identity_name`; returns the id.
    pub fn create(&self, identity_name: &str) -> String {
        use rand::RngCore;
        let mut rng = crate::pool::seeded_rng(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(1),
        );
        let mut bytes = [0u8; 16];
        rng.fill_bytes(&mut bytes);
        let id = hex::encode(bytes);
        self.entries.insert(
            id.clone(),
            (
                identity_name.to_string(),
                std::time::Instant::now() + Self::TTL,
            ),
        );
        id
    }

    /// Identity name for a live session id; expired ids are pruned.
    pub fn lookup(&self, id: &str) -> Option<String> {
        let entry = self.entries.get(id)?;
        if entry.1 <= std::time::Instant::now() {
            drop(entry);
            self.entries.remove(id);
            return None;
        }
        Some(entry.0.clone())
    }

    /// Destroy a session (logout); true when one existed.
    pub fn destroy(&self, id: &str) -> bool {
        self.entries.remove(id).is_some()
    }
}

/// SHA-256 hex of a token — the on-disk form for `key_hash` entries.
/// Operators generate it with any SHA-256 tool over the exact token.
pub fn hash_token(token: &str) -> String {
    let mut h = Sha256::new();
    h.update(token.as_bytes());
    hex::encode(h.finalize())
}

/// Authenticate a `Bearer …` header value against master + client keys
/// in the given config snapshot. Returns None when unauthenticated
/// or when a matched client key has expired.
pub fn authenticate(config: &Config, authorization: &str, now_unix: u64) -> Option<ClientIdentity> {
    let token = authorization.strip_prefix("Bearer ")?;
    let token_hash = util::sha256(token);

    // Master key first (existing behavior preserved exactly).
    let master_hash = config.gateway_key_hash();
    if util::constant_time_eq(&token_hash, &master_hash) {
        return Some(ClientIdentity::master());
    }

    for entry in &config.auth.client_keys {
        let Some(expected) = &entry.resolved_hash else {
            continue;
        };
        if !util::constant_time_eq(&token_hash, expected) {
            continue;
        }
        if let Some(exp) = entry.expires_at {
            if now_unix >= exp {
                return None;
            }
        }
        return Some(ClientIdentity {
            name: entry.name.clone(),
            allowed_models: entry.allowed_models.clone(),
            is_master: false,
            allowed_ips: entry.allowed_ips.clone(),
            org: entry.org.clone(),
            team: entry.team.clone(),
            role: entry
                .role
                .as_deref()
                .and_then(Role::parse)
                .unwrap_or_default(),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg_with_client(hash_of: &str, extra: &str) -> Config {
        let toml_in = format!(
            r#"
[auth]
gateway_key = "master-secret"
[[auth.client_keys]]
name = "alice"
key_hash = "{hash_of}"
{extra}
[[pool.keys]]
name = "g"
key = "sk-g"
[models.aliases]
"fast" = "gpt-4o-mini"
"slow" = "gpt-4o"
"#
        );
        let mut cfg: Config = toml::from_str(&toml_in).unwrap();
        cfg.resolve_env_refs().unwrap();
        cfg
    }

    #[test]
    fn master_and_client_authentication() {
        let cfg = cfg_with_client(&hash_token("alice-token"), "");
        let master = authenticate(&cfg, "Bearer master-secret", 100).unwrap();
        assert!(master.is_master);
        assert!(master.allows_model(Some("anything")));

        let alice = authenticate(&cfg, "Bearer alice-token", 100).unwrap();
        assert_eq!(alice.name, "alice");
        assert!(!alice.is_master);

        assert!(authenticate(&cfg, "Bearer wrong", 100).is_none());
        assert!(authenticate(&cfg, "alice-token", 100).is_none());
        assert!(authenticate(&cfg, "", 100).is_none());
    }

    #[test]
    fn expiry_and_allowlist() {
        let cfg = cfg_with_client(
            &hash_token("alice-token"),
            "allowed_models = [\"fast\"]\nexpires_at = 1000",
        );
        let id = authenticate(&cfg, "Bearer alice-token", 999).unwrap();
        assert!(id.allows_model(Some("fast")));
        assert!(!id.allows_model(Some("slow")));
        assert!(id.allows_model(None));
        // At/after expiry: rejected like a wrong key.
        assert!(authenticate(&cfg, "Bearer alice-token", 1000).is_none());
        assert!(authenticate(&cfg, "Bearer alice-token", 1001).is_none());
    }
}
