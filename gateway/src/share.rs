//! Persistent admin-created shares (persistent-share, 7e).
//!
//! A share is an immutable, secret-free snapshot of alias
//! resolution, stored as one JSON file per share under
//! `[share].data_dir` so it survives restarts. Only master/admin
//! may create or revoke (handlers in `admin.rs`); anyone
//! authenticated may read (`GET /share/{id}`, HTML or JSON).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::Config;
use crate::proxy::{apply_security_headers, json_error_with};
use crate::state::SharedState;

/// One deployment's shareable (secret-free) shape.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareDeployment {
    pub name: String,
    pub weight: u32,
    pub provider: Option<String>,
}

/// One alias's shareable resolution snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareAlias {
    pub alias: String,
    pub provider: Option<String>,
    pub upstream_model: String,
    pub base_url: String,
    pub deployments: Vec<ShareDeployment>,
    pub strategy: String,
    pub context_window_tokens: Option<u64>,
    pub max_output_tokens: Option<u64>,
}

/// A whole share snapshot (immutable once written).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareSnapshot {
    pub id: String,
    pub title: Option<String>,
    pub created_at_unix: u64,
    pub expires_at_unix: Option<u64>,
    pub created_by: String,
    pub aliases: Vec<ShareAlias>,
}

impl ShareSnapshot {
    fn expired(&self, now_unix: u64) -> bool {
        self.expires_at_unix.is_some_and(|exp| now_unix >= exp)
    }
}

/// Summary row for the admin list endpoint.
#[derive(Debug, Clone, Serialize)]
pub struct ShareSummary {
    pub id: String,
    pub title: Option<String>,
    pub created_at_unix: u64,
    pub expires_at_unix: Option<u64>,
    pub created_by: String,
    pub aliases: Vec<String>,
}

/// Build the secret-free snapshot for `aliases` from the live
/// config. Returns `Err(unknown_alias)` naming the first unknown
/// alias (the handler maps it to 400). Secrets (keys, tokens,
/// operator prompts, session tokens) are never copied here —
/// only resolution facts.
pub fn build_snapshot(
    cfg: &Config,
    id: String,
    title: Option<String>,
    created_by: String,
    aliases: &[String],
    expires_at_unix: Option<u64>,
) -> Result<ShareSnapshot, String> {
    let mut out = Vec::new();
    for alias in aliases {
        let Some(deps) = cfg.deployments_for(alias) else {
            return Err(alias.clone());
        };
        let first = &deps[0];
        out.push(ShareAlias {
            alias: alias.clone(),
            provider: first.provider.clone(),
            upstream_model: first.upstream_model.clone(),
            base_url: first.base_url.clone(),
            deployments: deps
                .iter()
                .map(|d| ShareDeployment {
                    name: d.name.clone(),
                    weight: d.weight,
                    provider: d.provider.clone(),
                })
                .collect(),
            strategy: format!("{:?}", cfg.strategy_for(alias)).to_lowercase(),
            context_window_tokens: first.context_window_tokens,
            max_output_tokens: first.max_output_tokens,
        });
    }
    Ok(ShareSnapshot {
        id,
        title,
        created_at_unix: now_unix(),
        expires_at_unix,
        created_by,
        aliases: out,
    })
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Generate a share id: 128 bits of randomness as 32 hex chars.
pub fn generate_id() -> String {
    use rand::RngCore;
    let mut rng = crate::pool::seeded_rng(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1),
    );
    let mut bytes = [0u8; 16];
    rng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}

/// A share id is exactly 32 lowercase hex chars. Anything else is
/// rejected before touching the filesystem (path traversal safe).
pub fn is_valid_share_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// File-backed share store: one `<id>.json` per share.
pub struct ShareStore {
    dir: PathBuf,
}

impl ShareStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path_for(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    /// Write atomically: temp file in the same directory + rename.
    pub fn put(&self, snap: &ShareSnapshot) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(format!(".{}.tmp", snap.id));
        let body = serde_json::to_string_pretty(snap)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(&tmp, body)?;
        std::fs::rename(&tmp, self.path_for(&snap.id))?;
        Ok(())
    }

    /// Load one live share. `None` for unknown id, malformed id,
    /// corrupt file, or expired share — callers answer 404.
    pub fn get(&self, id: &str) -> Option<ShareSnapshot> {
        if !is_valid_share_id(id) {
            return None;
        }
        let text = std::fs::read_to_string(self.path_for(id)).ok()?;
        let snap: ShareSnapshot = serde_json::from_str(&text).ok()?;
        if snap.expired(now_unix()) {
            return None;
        }
        Some(snap)
    }

    /// Summaries for the admin list (expired shares excluded).
    pub fn list(&self) -> Vec<ShareSummary> {
        let now = now_unix();
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return out;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(id) = name.strip_suffix(".json") else {
                continue;
            };
            if !is_valid_share_id(id) {
                continue;
            }
            if let Some(snap) = self.get(id) {
                if snap.expired(now) {
                    continue;
                }
                out.push(ShareSummary {
                    id: snap.id,
                    title: snap.title,
                    created_at_unix: snap.created_at_unix,
                    expires_at_unix: snap.expires_at_unix,
                    created_by: snap.created_by,
                    aliases: snap.aliases.iter().map(|a| a.alias.clone()).collect(),
                });
            }
        }
        out.sort_by_key(|s| s.created_at_unix);
        out
    }

    /// Delete a share file; true when a file was removed.
    pub fn revoke(&self, id: &str) -> bool {
        if !is_valid_share_id(id) {
            return false;
        }
        std::fs::remove_file(self.path_for(id)).is_ok()
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Render the read-only HTML page for a snapshot. Every dynamic
/// value is escaped (config values are operator-controlled text,
/// treated as untrusted here).
pub fn render_html(snap: &ShareSnapshot) -> String {
    let title = snap
        .title
        .as_deref()
        .map(esc)
        .unwrap_or_else(|| "Shared configuration".to_string());
    let mut rows = String::new();
    for a in &snap.aliases {
        let deps: Vec<String> = a
            .deployments
            .iter()
            .map(|d| {
                format!(
                    "{} (w={}{})",
                    esc(&d.name),
                    d.weight,
                    d.provider
                        .as_deref()
                        .map(|p| format!(", {}", esc(p)))
                        .unwrap_or_default()
                )
            })
            .collect();
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
            esc(&a.alias),
            esc(a.provider.as_deref().unwrap_or("-")),
            esc(&a.upstream_model),
            esc(&a.base_url),
            deps.join("; "),
            esc(&a.strategy),
        ));
    }
    let expires = snap
        .expires_at_unix
        .map(|t| t.to_string())
        .unwrap_or_else(|| "never".to_string());
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
<title>{title}</title><style>body{{font-family:monospace;margin:2rem}}table{{border-collapse:collapse}}td,th{{border:1px solid #999;padding:.3rem .6rem}}</style></head>\
<body><h1>{title}</h1>\
<p>Created by {creator} at {created} &middot; expires: {expires} &middot; read-only snapshot (no secrets)</p>\
<table><tr><th>Alias</th><th>Provider</th><th>Upstream model</th><th>Base URL</th><th>Deployments</th><th>Strategy</th></tr>\n{rows}</table>\
</body></html>",
        creator = esc(&snap.created_by),
        created = snap.created_at_unix,
        expires = esc(&expires),
        rows = rows,
    )
}

#[derive(serde::Deserialize)]
pub struct ShareReadQuery {
    #[serde(default)]
    pub format: Option<String>,
}

/// `GET /share/{id}` — any authenticated identity may read.
/// `?format=json` returns the snapshot JSON; default is HTML.
pub async fn handle_share_read(
    State(state): State<Arc<SharedState>>,
    AxumPath(id): AxumPath<String>,
    headers: axum::http::HeaderMap,
    Query(q): Query<ShareReadQuery>,
) -> Response {
    let authorization = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let identity = {
        let cfg = state.config.cfg.read().await;
        crate::auth::authenticate(&cfg, authorization, now_unix())
    };
    let Some(identity) = identity else {
        let mut r = json_error_with(
            StatusCode::UNAUTHORIZED,
            "invalid gateway key",
            "invalid_request_error",
            "invalid_api_key",
            None,
        );
        apply_security_headers(&mut r);
        return r;
    };
    let _ = &identity;
    let Some(snap) = state.config.share_store.get(&id) else {
        let mut r = json_error_with(
            StatusCode::NOT_FOUND,
            "share not found",
            "invalid_request_error",
            "share_not_found",
            None,
        );
        apply_security_headers(&mut r);
        return r;
    };
    state.admin.record_read(&identity.name, &id);
    if q.format.as_deref() == Some("json") {
        let mut r = axum::Json(json!({
            "id": snap.id,
            "title": snap.title,
            "created_at_unix": snap.created_at_unix,
            "expires_at_unix": snap.expires_at_unix,
            "created_by": snap.created_by,
            "aliases": snap.aliases,
        }))
        .into_response();
        apply_security_headers(&mut r);
        r
    } else {
        let mut r = Html(render_html(&snap)).into_response();
        apply_security_headers(&mut r);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "gatewhy-share-test-{tag}-{}",
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    fn sample() -> ShareSnapshot {
        ShareSnapshot {
            id: "a".repeat(32),
            title: Some("<script>x</script>".to_string()),
            created_at_unix: 1_700_000_000,
            expires_at_unix: None,
            created_by: "master".to_string(),
            aliases: vec![ShareAlias {
                alias: "fast".to_string(),
                provider: Some("openai".to_string()),
                upstream_model: "gpt-x".to_string(),
                base_url: "https://api.example.com".to_string(),
                deployments: vec![ShareDeployment {
                    name: "main".to_string(),
                    weight: 1,
                    provider: None,
                }],
                strategy: "weighted".to_string(),
                context_window_tokens: Some(128_000),
                max_output_tokens: None,
            }],
        }
    }

    #[test]
    fn store_round_trip_and_traversal_rejected() {
        let dir = temp_dir("rt");
        let store = ShareStore::new(dir.clone());
        let snap = sample();
        store.put(&snap).unwrap();
        let got = store.get(&snap.id).expect("round trip");
        assert_eq!(got.aliases[0].alias, "fast");
        // Traversal / malformed ids never reach the filesystem.
        assert!(store.get("../etc/passwd").is_none());
        assert!(store.get("").is_none());
        assert!(store.get(&"A".repeat(32)).is_none(), "uppercase rejected");
        assert!(store.get(&"a".repeat(31)).is_none());
        assert!(!store.revoke("../x"));
        assert!(store.revoke(&snap.id));
        assert!(store.get(&snap.id).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn expired_and_corrupt_are_absent() {
        let dir = temp_dir("exp");
        let store = ShareStore::new(dir.clone());
        let mut snap = sample();
        snap.id = "b".repeat(32);
        snap.expires_at_unix = Some(1); // long past
        store.put(&snap).unwrap();
        assert!(
            store.get(&snap.id).is_none(),
            "expired share reads as absent"
        );
        // Corrupt file -> None, never panic.
        let id = "c".repeat(32);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{id}.json")), "not json").unwrap();
        assert!(store.get(&id).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn html_escapes_config_values() {
        let html = render_html(&sample());
        assert!(!html.contains("<script>"), "title must be escaped");
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("fast"));
        assert!(html.contains("gpt-x"));
    }
}
