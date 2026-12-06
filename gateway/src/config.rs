use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use notify::Watcher;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::sync::RwLock;
use tracing::{error, info};

use crate::pool::{KeyEntry, PoolState};
use crate::secret::SecretString;
use crate::state::SharedState;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("config file not found: {0}")]
    NotFound(PathBuf),
    #[error("failed to read config: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to parse TOML: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("watch error: {0}")]
    Watch(String),
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerConfig {
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_body_limit_mb")]
    pub body_limit_mb: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        ServerConfig {
            host: default_host(),
            port: default_port(),
            body_limit_mb: default_body_limit_mb(),
        }
    }
}

fn default_host() -> String {
    "127.0.0.1".into()
}
fn default_port() -> u16 {
    8080
}
fn default_body_limit_mb() -> usize {
    16
}

/// Optional per-identity rate limits (rate-limiting change).
/// Absent fields mean unlimited for that dimension; the whole
/// struct absent means the identity is never rate-limited.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, serde::Serialize)]
pub struct RateLimitConfig {
    #[serde(default)]
    pub requests_per_minute: Option<u64>,
    #[serde(default)]
    pub tokens_per_minute: Option<u64>,
    #[serde(default)]
    pub max_concurrency: Option<u32>,
}

impl RateLimitConfig {
    pub fn has_limits(&self) -> bool {
        self.requests_per_minute.is_some()
            || self.tokens_per_minute.is_some()
            || self.max_concurrency.is_some()
    }

    pub fn validate(&self, ctx: &str) -> Result<(), String> {
        if self.requests_per_minute == Some(0)
            || self.tokens_per_minute == Some(0)
            || self.max_concurrency == Some(0)
        {
            return Err(format!(
                "{ctx} rate limit values must be at least 1 when set"
            ));
        }
        Ok(())
    }
}

/// Price for one upstream model in micro-USD per 1k tokens
/// (usage-store-budget change).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
pub struct ModelPrice {
    #[serde(default)]
    pub prompt_per_1k_micro_usd: u64,
    #[serde(default)]
    pub completion_per_1k_micro_usd: u64,
}

/// `[pricing]` table: upstream model name -> price.
pub type PricingConfig = std::collections::HashMap<String, ModelPrice>;

#[derive(Debug, Clone, Deserialize)]
pub struct AuthConfig {
    pub gateway_key: SecretString,
    /// Cumulative cost budget for the master identity (micro-USD).
    /// Absent = unlimited.
    #[serde(default)]
    pub budget_usd_micro: Option<u64>,
    /// Per-client virtual keys (virtual-keys change). Empty = master
    /// gateway key only, exactly the pre-existing behavior.
    #[serde(default)]
    pub client_keys: Vec<ClientKeyEntry>,
    /// Rate limits for the master identity. Absent = unlimited.
    #[serde(default)]
    pub rate_limit: Option<RateLimitConfig>,
}

/// One virtual client key. Exactly one credential source is required:
/// `key_hash` (hex SHA-256 of the token) or `key_env` (`env:VAR`
/// reference resolved at load, then hashed in memory — the value is
/// never kept). `resolved_hash` is filled during load.
#[derive(Debug, Clone, Deserialize)]
pub struct ClientKeyEntry {
    pub name: String,
    #[serde(default)]
    pub key_hash: Option<String>,
    #[serde(default)]
    pub key_env: Option<SecretString>,
    #[serde(default)]
    pub allowed_models: Option<Vec<String>>,
    #[serde(default)]
    pub expires_at: Option<u64>,
    /// Optional per-client rate limits (rate-limiting change).
    #[serde(default)]
    pub rate_limit: Option<RateLimitConfig>,
    /// Cumulative cost budget for this identity (micro-USD).
    #[serde(default)]
    pub budget_usd_micro: Option<u64>,
    /// Source-IP allowlist: IP or CIDR entries (v4/v6). Absent = any
    /// source accepted. Matching uses the TCP connection address,
    /// never forwarded headers (guardrails change).
    #[serde(default)]
    pub allowed_ips: Option<Vec<String>>,
    /// Tenancy labels (tenancy-rbac change): free-form org/team names
    /// carried into identity, usage aggregates, and audit records.
    #[serde(default)]
    pub org: Option<String>,
    #[serde(default)]
    pub team: Option<String>,
    /// `admin` | `member` | `viewer` (default member). The master
    /// gateway key acts as role `master` above all of these.
    #[serde(default)]
    pub role: Option<String>,
    #[serde(skip)]
    pub resolved_hash: Option<[u8; 32]>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProxyConfig {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<SecretString>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpstreamConfig {
    #[serde(default = "default_base_url")]
    pub base_url: String,
    #[serde(default = "default_connect_timeout")]
    pub connect_timeout_secs: u64,
    #[serde(default = "default_request_timeout")]
    pub request_timeout_secs: u64,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    /// Ceiling for a single 429 cooldown, even when upstream sends a
    /// larger `Retry-After` (retry-after-backoff change).
    #[serde(default = "default_max_cooldown_secs")]
    pub max_cooldown_secs: u64,
    /// Base for the exponential inter-attempt backoff (full jitter).
    #[serde(default = "default_retry_backoff_base_ms")]
    pub retry_backoff_base_ms: u64,
    /// Ceiling for the inter-attempt backoff cap.
    #[serde(default = "default_retry_backoff_max_ms")]
    pub retry_backoff_max_ms: u64,
    /// Idle interval after which a `: ping` SSE comment is injected
    /// into a silent upstream stream (streaming-hardening change).
    #[serde(default = "default_stream_heartbeat_secs")]
    pub stream_heartbeat_secs: u64,
    /// TTFT budget for streams (stream-timeouts, 6c): seconds from
    /// relay start until the first upstream byte. 0 = disabled
    /// (default; behavior identical to before).
    #[serde(default)]
    pub stream_ttft_timeout_secs: u64,
    /// Idle budget for streams (stream-timeouts, 6c): maximum gap
    /// between successive upstream bytes. 0 = disabled (default).
    #[serde(default)]
    pub stream_idle_timeout_secs: u64,
    #[serde(default)]
    pub proxy: Option<ProxyConfig>,
}

impl Default for UpstreamConfig {
    fn default() -> Self {
        UpstreamConfig {
            base_url: default_base_url(),
            connect_timeout_secs: default_connect_timeout(),
            request_timeout_secs: default_request_timeout(),
            max_retries: default_max_retries(),
            max_cooldown_secs: default_max_cooldown_secs(),
            retry_backoff_base_ms: default_retry_backoff_base_ms(),
            retry_backoff_max_ms: default_retry_backoff_max_ms(),
            stream_heartbeat_secs: default_stream_heartbeat_secs(),
            stream_ttft_timeout_secs: 0,
            stream_idle_timeout_secs: 0,
            proxy: None,
        }
    }
}

fn default_max_cooldown_secs() -> u64 {
    1800
}
fn default_retry_backoff_base_ms() -> u64 {
    100
}
fn default_retry_backoff_max_ms() -> u64 {
    2000
}
fn default_stream_heartbeat_secs() -> u64 {
    15
}

fn default_base_url() -> String {
    "https://api.openai.com".into()
}
fn default_connect_timeout() -> u64 {
    10
}
fn default_request_timeout() -> u64 {
    120
}
fn default_max_retries() -> u32 {
    2
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PoolConfig {
    #[serde(default)]
    pub keys: Vec<KeyEntry>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ModelsConfig {
    #[serde(default)]
    pub aliases: HashMap<String, String>,
    /// Explicit per-alias deployment lists (ADR-0007). Absent alias
    /// falls back to one implicit deployment over the global upstream
    /// and global key pool — legacy behavior, unchanged.
    #[serde(default)]
    pub deployments: HashMap<String, Vec<Deployment>>,
    /// Per-alias deployment selection strategy (ADR-0007).
    #[serde(default)]
    pub strategies: HashMap<String, String>,
    /// Model profiles (provider-model-alias, 7a): `name -> profile`.
    #[serde(default)]
    pub profiles: HashMap<String, ModelProfile>,
    /// Per-alias overrides (7a): `alias -> profile` with optional
    /// context-window override; richer knobs land in 7b.
    #[serde(default)]
    pub alias_profiles: HashMap<String, AliasProfile>,
}

/// Known selection strategies (deployment-selection change).
/// Since selection-metrics (6b), `LeastBusy`/`LowestLatency` order by
/// real per-deployment metrics (in-flight count / latency EMA)
/// instead of behaving as `Weighted` — see ADR-0007 as updated by 6b.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectionStrategy {
    #[default]
    Weighted,
    RoundRobin,
    Priority,
    LeastBusy,
    LowestLatency,
}

impl SelectionStrategy {
    pub fn parse(s: &str) -> Option<SelectionStrategy> {
        match s {
            "weighted" => Some(Self::Weighted),
            "round_robin" => Some(Self::RoundRobin),
            "priority" => Some(Self::Priority),
            "least_busy" => Some(Self::LeastBusy),
            "lowest_latency" => Some(Self::LowestLatency),
            _ => None,
        }
    }

    /// True when this strategy currently behaves as `Weighted`
    /// because it has no ordering of its own. Since 6b every known
    /// strategy orders deployments by its own rule, so this is
    /// always false; kept as the explicit contract for the
    /// historical fallback period (and any future strategy that
    /// temporarily aliases Weighted must say so here).
    pub fn is_weighted_fallback(&self) -> bool {
        false
    }
}

/// Per-deployment circuit breaker tuning (deployment-resilience):
/// open after `failure_threshold` consecutive failures for `open_secs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CircuitConfig {
    pub failure_threshold: u32,
    pub open_secs: u64,
}

impl Default for CircuitConfig {
    fn default() -> Self {
        CircuitConfig {
            failure_threshold: 5,
            open_secs: 30,
        }
    }
}

impl<'de> Deserialize<'de> for CircuitConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default = "default_circuit_threshold")]
            failure_threshold: u32,
            #[serde(default = "default_circuit_open")]
            open_secs: u64,
        }
        let raw = Raw::deserialize(deserializer)?;
        Ok(CircuitConfig {
            failure_threshold: raw.failure_threshold,
            open_secs: raw.open_secs,
        })
    }
}

fn default_circuit_threshold() -> u32 {
    5
}
fn default_circuit_open() -> u64 {
    30
}

/// Shared provider profile (`[providers.<name>]`, provider-model-alias 7a):
/// one `base_url`/dialect/key pool reused by many deployments and aliases.
/// All fields used to live only on `Deployment`; a deployment that sets
/// them directly still wins over the profile it references.
#[derive(Debug, Clone, Deserialize)]
pub struct ProviderProfile {
    pub base_url: String,
    /// Wire-dialect selector (ADR-0009): absent/unknown = OpenAI
    /// passthrough; `"anthropic"`, `"azure"`, `"gemini"`, `"bedrock"`
    /// select adapters.
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub api_version: Option<String>,
    #[serde(default)]
    pub deployment_name: Option<String>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub session_token: Option<String>,
    #[serde(default)]
    pub keys: Vec<crate::pool::KeyEntry>,
}

/// Shared model profile (`[models.profiles.<name>]`, 7a): the upstream
/// model plus default context/output limits. Many aliases can point at
/// one profile.
#[derive(Debug, Clone, Deserialize)]
pub struct ModelProfile {
    /// Name of a `[providers.*]` profile this model runs on.
    /// Absent = the global `[upstream]` + global pool (legacy form).
    #[serde(default)]
    pub provider: Option<String>,
    pub upstream_model: String,
    #[serde(default)]
    pub context_window_tokens: Option<u64>,
    #[serde(default)]
    pub max_output_tokens: Option<u64>,
}

/// Sampling-parameter bounds/defaults for one alias (7b). `defaults`
/// fill values the client omitted; `maximums` reject client values
/// above them. All fields optional; absent struct = no bounds.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct ParameterLimits {
    #[serde(default)]
    pub temperature: Option<f64>,
    #[serde(default)]
    pub top_p: Option<f64>,
    #[serde(default)]
    pub max_output_tokens: Option<u64>,
}

/// Per-alias profile (`[models.alias_profiles.<alias>]`, 7a + 7b):
/// the alias inherits its model profile and may override context
/// limits, injection behavior, client access, sampling bounds,
/// streaming/tools switches, and auto-compact behavior. Every knob
/// is optional; absent = inherit/legacy behavior.
///
/// Since multi-model-alias, `model_profiles` (a list) may replace
/// the single `model_profile`: the alias then resolves to one
/// synthetic deployment per listed profile, in list order — models
/// from different providers/dialects behind one public alias.
/// Setting both fields is rejected at load.
#[derive(Debug, Clone, Deserialize)]
pub struct AliasProfile {
    #[serde(default)]
    pub model_profile: String,
    /// Multi-model alias (multi-model-alias): model profile names
    /// whose deployments fan out behind this one alias. Mutually
    /// exclusive with `model_profile`.
    #[serde(default)]
    pub model_profiles: Option<Vec<String>>,
    #[serde(default)]
    pub context_window_tokens: Option<u64>,
    /// Injection decision for this alias (7b). Absent = legacy
    /// `[prompt.inject]` table.
    #[serde(default)]
    pub inject: Option<bool>,
    /// Operator prompt used for THIS alias when injection is active
    /// (7b; supports `env:` refs like other secrets).
    #[serde(default)]
    pub system_prompt: Option<SecretString>,
    /// Identity names allowed to use this alias (7b). Absent = any
    /// identity passing its own model allowlist. Master is `"master"`.
    #[serde(default)]
    pub allowed_client_names: Option<Vec<String>>,
    /// Sampling defaults/maximums (7b). Chat completions only.
    #[serde(default)]
    pub parameters: Option<ParameterBounds>,
    /// Behavior switches (7b). Absent = allowed.
    #[serde(default)]
    pub allow_streaming: Option<bool>,
    #[serde(default)]
    pub allow_tools: Option<bool>,
    /// Deterministic middle-turn dropping when over the context
    /// limit (7b). Absent/false = reject 413 immediately (legacy).
    #[serde(default)]
    pub auto_compact: Option<bool>,
    /// Semantic response cache for this alias (7c). Absent/false =
    /// disabled (legacy behavior). Only ever consulted for
    /// non-streaming text chat, and only with an embedding model.
    #[serde(default)]
    pub semantic_cache: Option<bool>,
    /// Cosine-similarity threshold for semantic hits (7c), in (0, 1];
    /// default 0.95.
    #[serde(default)]
    pub semantic_similarity: Option<f64>,
    /// Per-entry semantic-cache TTL in seconds (7c); default 3600.
    #[serde(default)]
    pub semantic_ttl_secs: Option<u64>,
    /// Upstream embedding model name (7c). Cache stays inactive
    /// (stated no-op) when unset.
    #[serde(default)]
    pub embedding_model: Option<String>,
    /// Blocks kept from the recent end when compacting (7b,
    /// default 4; must be ≥ 1 when set).
    #[serde(default)]
    pub keep_recent_turns: Option<u32>,
}

/// `parameters = { defaults = {...}, maximums = {...} }` (7b).
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct ParameterBounds {
    #[serde(default)]
    pub defaults: Option<ParameterLimits>,
    #[serde(default)]
    pub maximums: Option<ParameterLimits>,
}

/// One upstream target for an alias (ADR-0007). `keys` empty means
/// "share the global pool"; a non-empty list is this deployment's own.
/// Since 7a a deployment may instead reference `provider_profile` and/or
/// `model_profile`; direct fields win, and `base_url`/`upstream_model`
/// become optional exactly when a profile supplies them.
#[derive(Debug, Clone, Deserialize)]
pub struct Deployment {
    pub name: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub upstream_model: String,
    /// Provider/model profiles this deployment inherits from (7a).
    #[serde(default)]
    pub provider_profile: Option<String>,
    #[serde(default)]
    pub model_profile: Option<String>,
    #[serde(default = "default_deployment_weight")]
    pub weight: u32,
    /// Wire-dialect selector (ADR-0009): absent/unknown = OpenAI
    /// passthrough; `"anthropic"` and `"azure"` select adapters.
    #[serde(default)]
    pub provider: Option<String>,
    /// Azure only (azure-adapter): `api-version` query value.
    /// Absent = `crate::provider::azure::DEFAULT_API_VERSION`.
    #[serde(default)]
    pub api_version: Option<String>,
    /// Azure only (azure-adapter): deployment name in the URL path.
    /// Absent = `upstream_model`.
    #[serde(default)]
    pub deployment_name: Option<String>,
    /// Bedrock only (bedrock-adapter): AWS region for the SigV4
    /// signing scope. Required when `provider = "bedrock"` (load
    /// validation rejects its absence). The host still comes from
    /// `base_url`.
    #[serde(default)]
    pub region: Option<String>,
    /// Bedrock only (bedrock-adapter): session token for temporary
    /// credentials (`x-amz-security-token`, signed). Absent = none.
    #[serde(default)]
    pub session_token: Option<String>,
    #[serde(default)]
    pub keys: Vec<crate::pool::KeyEntry>,
    /// Optional circuit breaker tuning; absent = defaults (5 / 30s).
    #[serde(default)]
    pub circuit: Option<CircuitConfig>,
    /// Optional per-deployment request timeout override (seconds).
    /// Applied as a per-request reqwest timeout; connect timeout
    /// override is accepted for forward-compat but connection setup
    /// remains governed by the shared client's connect timeout.
    #[serde(default)]
    pub request_timeout_secs: Option<u64>,
    #[serde(default)]
    pub connect_timeout_secs: Option<u64>,
    /// Total attempts allowed within this deployment per client
    /// request (ADR-0008 "steps"). Absent = `1 + max_retries` global.
    #[serde(default)]
    pub max_attempts: Option<u32>,
    /// In-flight attempt cap for this deployment. Absent = unlimited.
    #[serde(default)]
    pub max_concurrency: Option<u32>,
    /// Rough context guard: estimated tokens = ceil(json chars / 4)
    /// of the final upstream body; larger bodies are rejected 413
    /// before upstream contact. Absent = no guard (ADR-0008).
    #[serde(default)]
    pub max_context_tokens: Option<u64>,
    /// Per-deployment context window default (7b): the effective
    /// limit is the minimum of the set knobs along the chain.
    #[serde(default)]
    pub context_window_tokens: Option<u64>,
}

impl Default for Deployment {
    fn default() -> Self {
        Self {
            name: String::new(),
            base_url: String::new(),
            upstream_model: String::new(),
            provider_profile: None,
            model_profile: None,
            weight: 1,
            provider: None,
            api_version: None,
            deployment_name: None,
            region: None,
            session_token: None,
            keys: Vec::new(),
            circuit: None,
            request_timeout_secs: None,
            connect_timeout_secs: None,
            max_attempts: None,
            max_concurrency: None,
            max_context_tokens: None,
            context_window_tokens: None,
        }
    }
}

fn default_deployment_weight() -> u32 {
    1
}

/// Deployment identity used as pool partition key. The implicit
/// legacy deployment is `""` (global base_url + global pool).
pub const IMPLICIT_DEPLOYMENT_ID: &str = "";

/// Pool partition id for a shared provider profile (`[providers.*]`, 7a).
/// All deployments referencing the same provider profile share this
/// partition (cooldown/retire/semaphores), never a per-alias copy.
pub fn provider_pool_id(profile: &str) -> String {
    format!("provider:{profile}")
}

/// A deployment after config resolution: explicit entry or the
/// implicit legacy one, with its effective base_url and model.
/// Profile chain (7a): Global < ProviderProfile < ModelProfile <
/// AliasProfile < Deployment — direct deployment fields win.
#[derive(Debug, Clone)]
pub struct ResolvedDeployment {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub upstream_model: String,
    pub weight: u32,
    pub provider: Option<String>,
    pub api_version: Option<String>,
    pub deployment_name: Option<String>,
    pub region: Option<String>,
    pub session_token: Option<String>,
    pub uses_global_pool: bool,
    pub circuit: CircuitConfig,
    pub request_timeout_secs: Option<u64>,
    pub max_attempts: Option<u32>,
    pub max_concurrency: Option<u32>,
    pub max_context_tokens: Option<u64>,
    /// Profiles this deployment was resolved through (7a; None for
    /// legacy forms). Used by pool partitioning and later overrides.
    pub provider_profile: Option<String>,
    pub model_profile: Option<String>,
    /// Effective context window (alias ?? model) and output cap (model).
    pub context_window_tokens: Option<u64>,
    pub max_output_tokens: Option<u64>,
    /// Effective pool partition: own deployment id when it has local
    /// keys, `provider:<name>` when it shares a provider profile's
    /// pool, else the implicit global partition (`""`).
    pub pool_id: String,
    /// Per-alias overrides resolved for this deployment (7b).
    pub alias_overrides: AliasOverrides,
}

/// Effective per-alias operational overrides (7b), resolved from the
/// alias profile (deployment-level switches do not exist yet and are
/// not invented here). Legacy defaults when no alias profile applies.
#[derive(Debug, Clone, Default)]
pub struct AliasOverrides {
    pub inject: Option<bool>,
    pub system_prompt: Option<SecretString>,
    pub allowed_client_names: Option<Vec<String>>,
    pub param_defaults: ParameterLimits,
    pub param_maximums: ParameterLimits,
    pub allow_streaming: Option<bool>,
    pub allow_tools: Option<bool>,
    pub auto_compact: bool,
    pub keep_recent_turns: u32,
    /// Minimum of every context knob set in the chain (7b);
    /// None = no limit anywhere.
    pub effective_context_limit: Option<u64>,
    /// Semantic-cache settings (7c); None = disabled for this alias.
    pub semantic: Option<SemanticSettings>,
}

/// Resolved semantic-cache settings for one alias (7c).
#[derive(Debug, Clone)]
pub struct SemanticSettings {
    pub embedding_model: String,
    pub similarity: f64,
    pub ttl: std::time::Duration,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PromptConfig {
    #[serde(default)]
    pub system_prompt: SecretString,
    #[serde(default)]
    pub inject: HashMap<String, bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HealthConfig {
    #[serde(default = "default_probe_interval")]
    pub probe_interval_secs: u64,
}

impl Default for HealthConfig {
    fn default() -> Self {
        HealthConfig {
            probe_interval_secs: default_probe_interval(),
        }
    }
}

fn default_probe_interval() -> u64 {
    30
}

/// `[cache]` section (response-cache change): exact-match in-memory
/// response cache. Disabled by default — behavior identical to before.
#[derive(Debug, Clone, Deserialize)]
pub struct CacheConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_cache_ttl")]
    pub ttl_secs: u64,
    #[serde(default = "default_cache_max_entries")]
    pub max_entries: usize,
}

impl Default for CacheConfig {
    fn default() -> Self {
        CacheConfig {
            enabled: false,
            ttl_secs: default_cache_ttl(),
            max_entries: default_cache_max_entries(),
        }
    }
}

fn default_cache_ttl() -> u64 {
    300
}
fn default_cache_max_entries() -> usize {
    1024
}

/// `[telemetry]` section (telemetry-webhook change): generic webhook
/// exporter for usage records. Disabled unless `webhook_url` is set.
#[derive(Debug, Clone, Deserialize)]
pub struct TelemetryConfig {
    #[serde(default)]
    pub webhook_url: Option<SecretString>,
    #[serde(default = "default_telemetry_timeout")]
    pub timeout_secs: u64,
    #[serde(default = "default_telemetry_queue")]
    pub queue_capacity: usize,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        TelemetryConfig {
            webhook_url: None,
            timeout_secs: default_telemetry_timeout(),
            queue_capacity: default_telemetry_queue(),
        }
    }
}

fn default_telemetry_timeout() -> u64 {
    5
}
fn default_telemetry_queue() -> usize {
    256
}

/// `[share]` section (persistent-share, 7e): where share snapshots
/// live on disk so they survive restarts.
#[derive(Debug, Clone, Deserialize)]
pub struct ShareConfig {
    #[serde(default = "default_share_data_dir")]
    pub data_dir: String,
}

impl Default for ShareConfig {
    fn default() -> Self {
        Self {
            data_dir: default_share_data_dir(),
        }
    }
}

fn default_share_data_dir() -> String {
    "./shares".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    pub auth: AuthConfig,
    #[serde(default)]
    pub upstream: UpstreamConfig,
    #[serde(default)]
    pub pool: PoolConfig,
    #[serde(default)]
    pub models: ModelsConfig,
    #[serde(default)]
    pub prompt: PromptConfig,
    #[serde(default)]
    pub health: HealthConfig,
    /// `[pricing]` table (usage-store-budget change).
    #[serde(default)]
    pub pricing: PricingConfig,
    /// `[cache]` section (response-cache change).
    #[serde(default)]
    pub cache: CacheConfig,
    /// `[telemetry]` section (telemetry-webhook change).
    #[serde(default)]
    pub telemetry: TelemetryConfig,
    /// `[providers.<name>]` shared provider profiles (7a).
    #[serde(default)]
    pub providers: std::collections::HashMap<String, ProviderProfile>,
    /// `[share]` section (persistent-share, 7e).
    #[serde(default)]
    pub share: ShareConfig,
}

impl Config {
    pub fn load(path: &Path) -> Result<Config, ConfigError> {
        if !path.exists() {
            return Err(ConfigError::NotFound(path.to_path_buf()));
        }
        let raw = fs::read_to_string(path)?;
        let mut cfg: Config = toml::from_str(&raw)?;
        cfg.resolve_env_refs()?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Resolve `env:VAR` references in secret-bearing fields against the
    /// process environment (ADR-0006). A missing or empty variable rejects
    /// the load entirely — the caller keeps the old config (validate-before-
    /// swap). Error messages name the variable, never its value.
    pub fn resolve_env_refs(&mut self) -> Result<(), ConfigError> {
        resolve_secret_ref(&mut self.auth.gateway_key)?;
        if let Some(proxy) = &mut self.upstream.proxy {
            if let Some(pw) = &mut proxy.password {
                resolve_secret_ref(pw)?;
            }
        }
        for entry in &mut self.pool.keys {
            resolve_secret_ref(&mut entry.key)?;
        }
        for entry in &mut self.auth.client_keys {
            if let Some(env_ref) = &mut entry.key_env {
                resolve_secret_ref(env_ref)?;
                entry.resolved_hash = Some(crate::util::sha256(env_ref.expose()));
            } else if let Some(hex_hash) = &entry.key_hash {
                entry.resolved_hash = decode_sha256_hex(hex_hash);
            }
        }
        for deps in self.models.deployments.values_mut() {
            for dep in deps.iter_mut() {
                for entry in &mut dep.keys {
                    resolve_secret_ref(&mut entry.key)?;
                }
            }
        }
        for profile in self.providers.values_mut() {
            for entry in &mut profile.keys {
                resolve_secret_ref(&mut entry.key)?;
            }
        }
        resolve_secret_ref(&mut self.prompt.system_prompt)?;
        for ap in self.models.alias_profiles.values_mut() {
            if let Some(prompt) = &mut ap.system_prompt {
                resolve_secret_ref(prompt)?;
            }
        }
        Ok(())
    }

    /// SHA-256 of the gateway key plaintext, computed once at load time.
    /// `valid_auth` compares hashes constant-time instead of comparing
    /// plaintext (ADR-0006).
    pub fn gateway_key_hash(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(self.auth.gateway_key.expose().as_bytes());
        hasher.finalize().into()
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.upstream.max_cooldown_secs == 0 {
            return Err(ConfigError::Validation(
                "upstream.max_cooldown_secs must be at least 1".into(),
            ));
        }
        if self.upstream.retry_backoff_base_ms == 0 {
            return Err(ConfigError::Validation(
                "upstream.retry_backoff_base_ms must be at least 1".into(),
            ));
        }
        if self.upstream.stream_heartbeat_secs == 0 {
            return Err(ConfigError::Validation(
                "upstream.stream_heartbeat_secs must be at least 1".into(),
            ));
        }
        if self.upstream.retry_backoff_max_ms < self.upstream.retry_backoff_base_ms {
            return Err(ConfigError::Validation(
                "upstream.retry_backoff_max_ms must be >= retry_backoff_base_ms".into(),
            ));
        }
        if let Some(webhook) = &self.telemetry.webhook_url {
            if self.telemetry.timeout_secs == 0 || self.telemetry.queue_capacity == 0 {
                return Err(ConfigError::Validation(
                    "telemetry.timeout_secs and telemetry.queue_capacity must be at least 1 when webhook_url is set"
                        .into(),
                ));
            }
            let url = webhook.expose().trim();
            if !is_valid_webhook_url(url) {
                return Err(ConfigError::Validation(format!(
                    "telemetry.webhook_url '{url}' is not a valid http(s) URL"
                )));
            }
        }
        if self.cache.enabled && (self.cache.ttl_secs == 0 || self.cache.max_entries == 0) {
            return Err(ConfigError::Validation(
                "cache.ttl_secs and cache.max_entries must be at least 1 when enabled".into(),
            ));
        }
        if self.server.body_limit_mb == 0 {
            return Err(ConfigError::Validation(
                "server.body_limit_mb must be at least 1".into(),
            ));
        }
        if self.pool.keys.is_empty() {
            return Err(ConfigError::Validation(
                "pool.keys must contain at least one key".into(),
            ));
        }
        if self.auth.gateway_key.trim_is_empty() {
            return Err(ConfigError::Validation(
                "auth.gateway_key must not be empty".into(),
            ));
        }
        if self.auth.budget_usd_micro == Some(0) {
            return Err(ConfigError::Validation(
                "auth.budget_usd_micro must be at least 1 when set".into(),
            ));
        }
        for entry in &self.auth.client_keys {
            if entry.budget_usd_micro == Some(0) {
                return Err(ConfigError::Validation(format!(
                    "auth.client_keys['{}'] budget_usd_micro must be at least 1 when set",
                    entry.name
                )));
            }
        }
        if let Some(rl) = &self.auth.rate_limit {
            rl.validate("auth (master)")
                .map_err(ConfigError::Validation)?;
        }
        {
            let mut seen_clients: std::collections::HashSet<&str> =
                std::collections::HashSet::new();
            for entry in &self.auth.client_keys {
                if entry.name.trim().is_empty() {
                    return Err(ConfigError::Validation(
                        "auth.client_keys entry name must not be empty".into(),
                    ));
                }
                match (&entry.key_hash, &entry.key_env) {
                    (Some(_), Some(_)) | (None, None) => {
                        return Err(ConfigError::Validation(format!(
                            "auth.client_keys['{}'] must set exactly one of key_hash / key_env",
                            entry.name
                        )));
                    }
                    (Some(h), None) => {
                        if decode_sha256_hex(h).is_none() {
                            return Err(ConfigError::Validation(format!(
                                "auth.client_keys['{}'] key_hash must be 64 hex chars (SHA-256 of the token)",
                                entry.name
                            )));
                        }
                    }
                    (None, Some(_)) => {}
                }
                if let Some(rl) = &entry.rate_limit {
                    rl.validate(&format!("auth.client_keys['{}']", entry.name))
                        .map_err(ConfigError::Validation)?;
                }
                if let Some(role) = &entry.role {
                    if crate::auth::Role::parse(role).is_none() {
                        return Err(ConfigError::Validation(format!(
                            "auth.client_keys['{}'] role '{role}' is not one of admin/member/viewer",
                            entry.name
                        )));
                    }
                }
                if let Some(ips) = &entry.allowed_ips {
                    if ips.is_empty() {
                        return Err(ConfigError::Validation(format!(
                            "auth.client_keys['{}'] allowed_ips must not be empty when set",
                            entry.name
                        )));
                    }
                    for ip in ips {
                        if let Err(e) = crate::util::parse_ip_entry(ip) {
                            return Err(ConfigError::Validation(format!(
                                "auth.client_keys['{}'] {e}",
                                entry.name
                            )));
                        }
                    }
                }
                if let Some(models) = &entry.allowed_models {
                    if models.is_empty() || models.iter().any(|m| m.trim().is_empty()) {
                        return Err(ConfigError::Validation(format!(
                            "auth.client_keys['{}'] allowed_models must be non-empty strings when set",
                            entry.name
                        )));
                    }
                }
                if !seen_clients.insert(entry.name.as_str()) {
                    return Err(ConfigError::Validation(format!(
                        "auth.client_keys name '{}' is duplicated",
                        entry.name
                    )));
                }
            }
        }
        let mut seen_names: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for entry in &self.pool.keys {
            if entry.name.trim().is_empty() {
                return Err(ConfigError::Validation(
                    "pool.keys entry name must not be empty".into(),
                ));
            }
            if entry.key.trim_is_empty() {
                return Err(ConfigError::Validation(format!(
                    "pool key '{}' secret must not be empty",
                    entry.name
                )));
            }
            if entry.max_concurrency == Some(0) {
                return Err(ConfigError::Validation(format!(
                    "pool key '{}' max_concurrency must be at least 1 when set",
                    entry.name
                )));
            }
            if !seen_names.insert(entry.name.as_str()) {
                return Err(ConfigError::Validation(format!(
                    "pool key name '{}' is duplicated",
                    entry.name
                )));
            }
        }
        for alias in self.models.aliases.keys() {
            if alias.trim().is_empty() {
                return Err(ConfigError::Validation(
                    "models.aliases contains an empty alias key".into(),
                ));
            }
        }
        for (alias, raw) in &self.models.strategies {
            if alias.trim().is_empty() {
                return Err(ConfigError::Validation(
                    "models.strategies contains an empty alias key".into(),
                ));
            }
            if SelectionStrategy::parse(raw).is_none() {
                return Err(ConfigError::Validation(format!(
                    "models.strategies['{alias}'] = '{raw}' is not a known strategy"
                )));
            }
        }
        for (alias, deps) in &self.models.deployments {
            if alias.trim().is_empty() {
                return Err(ConfigError::Validation(
                    "models.deployments contains an empty alias key".into(),
                ));
            }
            if deps.is_empty() {
                return Err(ConfigError::Validation(format!(
                    "models.deployments['{alias}'] must contain at least one deployment"
                )));
            }
            let mut seen_dep_names: std::collections::HashSet<&str> =
                std::collections::HashSet::new();
            for dep in deps {
                if dep.name.trim().is_empty() {
                    return Err(ConfigError::Validation(format!(
                        "models.deployments['{alias}'] entry name must not be empty"
                    )));
                }
                // 7a: base_url/upstream_model may come from a profile;
                // after resolution neither may be empty.
                let resolved = self.resolve_deployment(alias, dep, None);
                if resolved.base_url.trim().is_empty() {
                    return Err(ConfigError::Validation(format!(
                        "deployment '{alias}/{}' base_url must not be empty",
                        dep.name
                    )));
                }
                if resolved.upstream_model.trim().is_empty() {
                    return Err(ConfigError::Validation(format!(
                        "deployment '{alias}/{}' upstream_model must not be empty",
                        dep.name
                    )));
                }
                if let Some(p) = &dep.provider_profile {
                    if !self.providers.contains_key(p) {
                        return Err(ConfigError::Validation(format!(
                            "deployment '{alias}/{}' references unknown provider profile '{p}'",
                            dep.name
                        )));
                    }
                }
                if let Some(mp) = &dep.model_profile {
                    if !self.models.profiles.contains_key(mp) {
                        return Err(ConfigError::Validation(format!(
                            "deployment '{alias}/{}' references unknown model profile '{mp}'",
                            dep.name
                        )));
                    }
                }
                if dep.weight == 0 {
                    return Err(ConfigError::Validation(format!(
                        "deployment '{alias}/{}' weight must be at least 1",
                        dep.name
                    )));
                }
                if let Some(c) = &dep.circuit {
                    if c.failure_threshold == 0 || c.open_secs == 0 {
                        return Err(ConfigError::Validation(format!(
                            "deployment '{alias}/{}' circuit threshold/open_secs must be at least 1",
                            dep.name
                        )));
                    }
                }
                if dep.request_timeout_secs == Some(0) || dep.connect_timeout_secs == Some(0) {
                    return Err(ConfigError::Validation(format!(
                        "deployment '{alias}/{}' timeouts must be at least 1 when set",
                        dep.name
                    )));
                }
                if dep.max_attempts == Some(0)
                    || dep.max_concurrency == Some(0)
                    || dep.max_context_tokens == Some(0)
                {
                    return Err(ConfigError::Validation(format!(
                        "deployment '{alias}/{}' policy knobs (max_attempts/max_concurrency/max_context_tokens) must be at least 1 when set",
                        dep.name
                    )));
                }
                // azure-adapter: values that land in a URL path/query
                // must be URL-safe, or the built URL is garbage. Only
                // checked when set (any provider may carry them, but
                // only azure's adapter interpolates them).
                for (field, value) in [
                    ("api_version", dep.api_version.as_deref()),
                    ("deployment_name", dep.deployment_name.as_deref()),
                    ("region", dep.region.as_deref()),
                ] {
                    if let Some(v) = value {
                        if v.trim().is_empty()
                            || v.chars()
                                .any(|c| matches!(c, '/' | '?' | '#' | ' ' | '\t' | '\n' | '\r'))
                        {
                            return Err(ConfigError::Validation(format!(
                                "deployment '{alias}/{}' {field} '{v}' must be non-empty and URL-safe (no '/', '?', '#', whitespace)",
                                dep.name
                            )));
                        }
                    }
                }
                // bedrock-adapter: SigV4 signing scope needs a region;
                // provider=bedrock without one can never sign — reject
                // at load instead of failing every request later.
                // 7a: the region may come from a provider profile,
                // so check the RESOLVED deployment.
                if resolved.provider.as_deref() == Some("bedrock")
                    && resolved
                        .region
                        .as_deref()
                        .map(str::trim)
                        .unwrap_or("")
                        .is_empty()
                {
                    return Err(ConfigError::Validation(format!(
                        "deployment '{alias}/{}' provider 'bedrock' requires region",
                        dep.name
                    )));
                }
                if let Some(token) = &dep.session_token {
                    if token.trim().is_empty() {
                        return Err(ConfigError::Validation(format!(
                            "deployment '{alias}/{}' session_token must not be empty when set",
                            dep.name
                        )));
                    }
                }
                if !seen_dep_names.insert(dep.name.as_str()) {
                    return Err(ConfigError::Validation(format!(
                        "deployment name '{}' duplicated for alias '{alias}'",
                        dep.name
                    )));
                }
                let mut seen_key_names: std::collections::HashSet<&str> =
                    std::collections::HashSet::new();
                for entry in &dep.keys {
                    if entry.name.trim().is_empty() {
                        return Err(ConfigError::Validation(format!(
                            "deployment '{alias}/{}' key entry name must not be empty",
                            dep.name
                        )));
                    }
                    if entry.key.trim_is_empty() {
                        return Err(ConfigError::Validation(format!(
                            "deployment '{alias}/{}' key '{}' secret must not be empty",
                            dep.name, entry.name
                        )));
                    }
                    if entry.max_concurrency == Some(0) {
                        return Err(ConfigError::Validation(format!(
                            "deployment '{alias}/{}' key '{}' max_concurrency must be at least 1 when set",
                            dep.name, entry.name
                        )));
                    }
                    if !seen_key_names.insert(entry.name.as_str()) {
                        return Err(ConfigError::Validation(format!(
                            "deployment '{alias}/{}' key name '{}' is duplicated",
                            dep.name, entry.name
                        )));
                    }
                }
            }
        }
        // provider-model-alias (7a): profile tables.
        for (name, profile) in &self.providers {
            if name.trim().is_empty() {
                return Err(ConfigError::Validation(
                    "providers contains an empty profile name".into(),
                ));
            }
            if profile.base_url.trim().is_empty() {
                return Err(ConfigError::Validation(format!(
                    "provider profile '{name}' base_url must not be empty"
                )));
            }
            for (field, value) in [
                ("api_version", profile.api_version.as_deref()),
                ("deployment_name", profile.deployment_name.as_deref()),
                ("region", profile.region.as_deref()),
            ] {
                if let Some(v) = value {
                    if v.trim().is_empty()
                        || v.chars()
                            .any(|c| matches!(c, '/' | '?' | '#' | ' ' | '\t' | '\n' | '\r'))
                    {
                        return Err(ConfigError::Validation(format!(
                            "provider profile '{name}' {field} '{v}' must be non-empty and URL-safe (no '/', '?', '#', whitespace)"
                        )));
                    }
                }
            }
            if profile.provider.as_deref() == Some("bedrock")
                && profile
                    .region
                    .as_deref()
                    .map(str::trim)
                    .unwrap_or("")
                    .is_empty()
            {
                return Err(ConfigError::Validation(format!(
                    "provider profile '{name}' provider 'bedrock' requires region"
                )));
            }
            if let Some(token) = &profile.session_token {
                if token.trim().is_empty() {
                    return Err(ConfigError::Validation(format!(
                        "provider profile '{name}' session_token must not be empty when set"
                    )));
                }
            }
            let mut seen_keys: std::collections::HashSet<&str> = std::collections::HashSet::new();
            for entry in &profile.keys {
                if entry.name.trim().is_empty() {
                    return Err(ConfigError::Validation(format!(
                        "provider profile '{name}' key entry name must not be empty"
                    )));
                }
                if entry.key.trim_is_empty() {
                    return Err(ConfigError::Validation(format!(
                        "provider profile '{name}' key '{}' secret must not be empty",
                        entry.name
                    )));
                }
                if entry.max_concurrency == Some(0) {
                    return Err(ConfigError::Validation(format!(
                        "provider profile '{name}' key '{}' max_concurrency must be at least 1 when set",
                        entry.name
                    )));
                }
                if !seen_keys.insert(entry.name.as_str()) {
                    return Err(ConfigError::Validation(format!(
                        "provider profile '{name}' key name '{}' is duplicated",
                        entry.name
                    )));
                }
            }
        }
        for (name, mp) in &self.models.profiles {
            if name.trim().is_empty() {
                return Err(ConfigError::Validation(
                    "models.profiles contains an empty profile name".into(),
                ));
            }
            if mp.upstream_model.trim().is_empty() {
                return Err(ConfigError::Validation(format!(
                    "model profile '{name}' upstream_model must not be empty"
                )));
            }
            if let Some(p) = &mp.provider {
                if !self.providers.contains_key(p) {
                    return Err(ConfigError::Validation(format!(
                        "model profile '{name}' references unknown provider profile '{p}'"
                    )));
                }
            }
            if mp.context_window_tokens == Some(0) || mp.max_output_tokens == Some(0) {
                return Err(ConfigError::Validation(format!(
                    "model profile '{name}' context/output tokens must be at least 1 when set"
                )));
            }
        }
        for (alias, ap) in &self.models.alias_profiles {
            if alias.trim().is_empty() {
                return Err(ConfigError::Validation(
                    "models.alias_profiles contains an empty alias key".into(),
                ));
            }
            // multi-model-alias: exactly one declaration form.
            let has_single = !ap.model_profile.trim().is_empty();
            let has_list = ap.model_profiles.is_some();
            if has_single && has_list {
                return Err(ConfigError::Validation(format!(
                    "alias profile '{alias}' sets both model_profile and model_profiles (choose one)"
                )));
            }
            if has_list {
                let list = ap.model_profiles.as_ref().unwrap();
                if list.is_empty() {
                    return Err(ConfigError::Validation(format!(
                        "alias profile '{alias}' model_profiles must not be empty when set"
                    )));
                }
                let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
                for name in list {
                    if name.trim().is_empty() {
                        return Err(ConfigError::Validation(format!(
                            "alias profile '{alias}' model_profiles entries must not be empty"
                        )));
                    }
                    if !seen.insert(name.as_str()) {
                        return Err(ConfigError::Validation(format!(
                            "alias profile '{alias}' model_profiles duplicates '{name}'"
                        )));
                    }
                    if !self.models.profiles.contains_key(name) {
                        return Err(ConfigError::Validation(format!(
                            "alias profile '{alias}' references unknown model profile '{name}'"
                        )));
                    }
                }
            } else if !self.models.profiles.contains_key(&ap.model_profile) {
                return Err(ConfigError::Validation(format!(
                    "alias profile '{alias}' references unknown model profile '{}'",
                    ap.model_profile
                )));
            }
            // Every resolved deployment of this alias must be
            // connectable (non-empty base_url + upstream model) —
            // catches profiles that resolve to nothing via the
            // fan-out path, not just explicit deployments.
            if let Some(deps) = self.deployments_for(alias) {
                for d in &deps {
                    if d.base_url.trim().is_empty() || d.upstream_model.trim().is_empty() {
                        return Err(ConfigError::Validation(format!(
                            "alias profile '{alias}' deployment '{}' resolves to empty base_url/upstream_model",
                            d.name
                        )));
                    }
                }
            }
            if ap.context_window_tokens == Some(0) {
                return Err(ConfigError::Validation(format!(
                    "alias profile '{alias}' context_window_tokens must be at least 1 when set"
                )));
            }
            if let Some(names) = &ap.allowed_client_names {
                if names.is_empty() || names.iter().any(|n| n.trim().is_empty()) {
                    return Err(ConfigError::Validation(format!(
                        "alias profile '{alias}' allowed_client_names must be non-empty strings when set"
                    )));
                }
            }
            if ap.keep_recent_turns == Some(0) {
                return Err(ConfigError::Validation(format!(
                    "alias profile '{alias}' keep_recent_turns must be at least 1 when set"
                )));
            }
            if let Some(sim) = ap.semantic_similarity {
                if !sim.is_finite() || sim <= 0.0 || sim > 1.0 {
                    return Err(ConfigError::Validation(format!(
                        "alias profile '{alias}' semantic_similarity must be in (0, 1] when set"
                    )));
                }
            }
            if ap.semantic_ttl_secs == Some(0) {
                return Err(ConfigError::Validation(format!(
                    "alias profile '{alias}' semantic_ttl_secs must be at least 1 when set"
                )));
            }
            if let Some(m) = &ap.embedding_model {
                if m.trim().is_empty() {
                    return Err(ConfigError::Validation(format!(
                        "alias profile '{alias}' embedding_model must not be empty when set"
                    )));
                }
            }
            if let Some(bounds) = &ap.parameters {
                for (label, limits) in
                    [("defaults", bounds.defaults), ("maximums", bounds.maximums)]
                {
                    if let Some(l) = limits {
                        if l.temperature.is_some_and(|v| !v.is_finite() || v < 0.0)
                            || l.top_p.is_some_and(|v| !v.is_finite() || v < 0.0)
                            || l.max_output_tokens == Some(0)
                        {
                            return Err(ConfigError::Validation(format!(
                                "alias profile '{alias}' parameters.{label} values must be finite and non-negative (max_output_tokens at least 1 when set)"
                            )));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

/// Semantic-cache settings for one alias profile (7c): active only
/// when explicitly enabled AND an embedding model is configured.
fn semantic_settings(ap: &AliasProfile) -> Option<SemanticSettings> {
    if ap.semantic_cache.unwrap_or(false)
        && ap
            .embedding_model
            .as_deref()
            .is_some_and(|m| !m.trim().is_empty())
    {
        Some(SemanticSettings {
            embedding_model: ap.embedding_model.clone().unwrap_or_default(),
            similarity: ap.semantic_similarity.unwrap_or(0.95),
            ttl: std::time::Duration::from_secs(ap.semantic_ttl_secs.unwrap_or(3600).max(1)),
        })
    } else {
        None
    }
}

/// Resolve effective per-alias overrides for one deployment (7b).
/// The effective context limit is the minimum of every knob set in
/// the chain; `keep_recent_turns` defaults to 4.
fn resolve_alias_overrides(
    alias_profile: Option<&AliasProfile>,
    dep_max_context: Option<u64>,
    dep_window: Option<u64>,
    model_window: Option<u64>,
) -> AliasOverrides {
    let effective_context_limit = [
        dep_max_context,
        dep_window,
        alias_profile.and_then(|ap| ap.context_window_tokens),
        model_window,
    ]
    .into_iter()
    .flatten()
    .min();
    match alias_profile {
        Some(ap) => AliasOverrides {
            inject: ap.inject,
            system_prompt: ap.system_prompt.clone(),
            allowed_client_names: ap.allowed_client_names.clone(),
            param_defaults: ap.parameters.and_then(|p| p.defaults).unwrap_or_default(),
            param_maximums: ap.parameters.and_then(|p| p.maximums).unwrap_or_default(),
            allow_streaming: ap.allow_streaming,
            allow_tools: ap.allow_tools,
            auto_compact: ap.auto_compact.unwrap_or(false),
            keep_recent_turns: ap.keep_recent_turns.unwrap_or(4).max(1),
            effective_context_limit,
            semantic: semantic_settings(ap),
        },
        None => AliasOverrides {
            effective_context_limit,
            keep_recent_turns: 4,
            ..Default::default()
        },
    }
}

impl Config {
    /// Effective upstream model for a deployment after profile
    /// inheritance (7a): direct field, else its model profile's.
    #[allow(dead_code)]
    fn effective_upstream_model(&self, dep: &Deployment) -> String {
        if !dep.upstream_model.trim().is_empty() {
            return dep.upstream_model.clone();
        }
        dep.model_profile
            .as_deref()
            .and_then(|n| self.models.profiles.get(n))
            .map(|mp| mp.upstream_model.clone())
            .unwrap_or_default()
    }

    /// Resolve a client-supplied model name through the alias map.
    /// Legacy single-model resolution (kept for prompt injection scope,
    /// which is defined over upstream model names). Since 7a also
    /// resolves alias profiles and profile-backed deployments.
    pub fn resolve_model(&self, model: &str) -> Option<String> {
        if let Some(u) = self.models.aliases.get(model) {
            return Some(u.clone());
        }
        if let Some(ap) = self.models.alias_profiles.get(model) {
            if let Some(mp) = self.models.profiles.get(&ap.model_profile) {
                return Some(mp.upstream_model.clone());
            }
        }
        self.models.deployments.get(model).and_then(|deps| {
            deps.first()
                .map(|d| self.effective_upstream_model(d))
                .filter(|s| !s.is_empty())
        })
    }

    /// Resolve one explicit deployment through the profile chain
    /// (7a): Global < ProviderProfile < ModelProfile < AliasProfile
    /// < Deployment. Direct deployment fields always win.
    fn resolve_deployment(
        &self,
        alias: &str,
        dep: &Deployment,
        alias_profile: Option<&AliasProfile>,
    ) -> ResolvedDeployment {
        let model_profile_name = dep
            .model_profile
            .clone()
            .or_else(|| alias_profile.map(|ap| ap.model_profile.clone()));
        let model_profile = model_profile_name
            .as_deref()
            .and_then(|n| self.models.profiles.get(n));
        let provider_profile_name = dep
            .provider_profile
            .clone()
            .or_else(|| model_profile.and_then(|mp| mp.provider.clone()));
        let provider_profile = provider_profile_name
            .as_deref()
            .and_then(|n| self.providers.get(n));

        let pick = |direct: &Option<String>, prof: Option<String>| direct.clone().or(prof);
        let base_url = {
            let direct = if dep.base_url.trim().is_empty() {
                None
            } else {
                Some(dep.base_url.clone())
            };
            // No global fallback for explicit deployments: an empty
            // base_url without a provider profile is a config error
            // (caught by validation), not a silent inherit.
            direct
                .or_else(|| provider_profile.map(|p| p.base_url.clone()))
                .unwrap_or_default()
        };
        let upstream_model = if !dep.upstream_model.trim().is_empty() {
            dep.upstream_model.clone()
        } else {
            model_profile
                .map(|mp| mp.upstream_model.clone())
                .unwrap_or_default()
        };
        let pool_id = if !dep.keys.is_empty() {
            format!("{alias}/{}", dep.name)
        } else if provider_profile.is_some() {
            provider_pool_id(provider_profile_name.as_deref().unwrap_or(""))
        } else {
            IMPLICIT_DEPLOYMENT_ID.to_string()
        };
        let uses_global_pool = pool_id == IMPLICIT_DEPLOYMENT_ID;
        ResolvedDeployment {
            id: format!("{alias}/{}", dep.name),
            name: dep.name.clone(),
            base_url,
            upstream_model,
            weight: dep.weight,
            provider: pick(
                &dep.provider,
                provider_profile.and_then(|p| p.provider.clone()),
            ),
            api_version: pick(
                &dep.api_version,
                provider_profile.and_then(|p| p.api_version.clone()),
            ),
            deployment_name: pick(
                &dep.deployment_name,
                provider_profile.and_then(|p| p.deployment_name.clone()),
            ),
            region: pick(&dep.region, provider_profile.and_then(|p| p.region.clone())),
            session_token: pick(
                &dep.session_token,
                provider_profile.and_then(|p| p.session_token.clone()),
            ),
            uses_global_pool,
            circuit: dep.circuit.unwrap_or_default(),
            request_timeout_secs: dep.request_timeout_secs,
            max_attempts: dep.max_attempts,
            max_concurrency: dep.max_concurrency,
            max_context_tokens: dep.max_context_tokens,
            provider_profile: provider_profile_name,
            model_profile: model_profile_name,
            context_window_tokens: dep
                .context_window_tokens
                .or_else(|| alias_profile.and_then(|ap| ap.context_window_tokens))
                .or_else(|| model_profile.and_then(|mp| mp.context_window_tokens)),
            max_output_tokens: model_profile.and_then(|mp| mp.max_output_tokens),
            pool_id: pool_id.clone(),
            alias_overrides: resolve_alias_overrides(
                alias_profile,
                dep.max_context_tokens,
                dep.context_window_tokens,
                model_profile.and_then(|mp| mp.context_window_tokens),
            ),
        }
    }

    /// Resolve an alias to its deployment list (ADR-0007; profiles in
    /// 7a; multi-model fan-out). Priority: explicit
    /// `[models.deployments]` entries; else an `[models.alias_profiles]`
    /// entry — with `model_profiles`, one synthetic deployment per
    /// listed profile in list order, otherwise one from its single
    /// model profile; else exactly one implicit deployment over
    /// the global `[upstream]` + legacy alias target + global pool —
    /// legacy behavior, unchanged.
    pub fn deployments_for(&self, alias: &str) -> Option<Vec<ResolvedDeployment>> {
        if let Some(deps) = self.models.deployments.get(alias) {
            let alias_profile = self.models.alias_profiles.get(alias);
            return Some(
                deps.iter()
                    .map(|d| self.resolve_deployment(alias, d, alias_profile))
                    .collect(),
            );
        }
        if let Some(ap) = self.models.alias_profiles.get(alias) {
            if let Some(list) = &ap.model_profiles {
                return Some(
                    list.iter()
                        .map(|profile_name| {
                            let synthetic = Deployment {
                                name: profile_name.clone(),
                                weight: 1,
                                model_profile: Some(profile_name.clone()),
                                ..Default::default()
                            };
                            self.resolve_deployment(alias, &synthetic, Some(ap))
                        })
                        .collect(),
                );
            }
            let synthetic = Deployment {
                name: "default".to_string(),
                weight: 1,
                ..Default::default()
            };
            return Some(vec![self.resolve_deployment(alias, &synthetic, Some(ap))]);
        }
        self.models.aliases.get(alias).map(|upstream_model| {
            vec![ResolvedDeployment {
                id: IMPLICIT_DEPLOYMENT_ID.to_string(),
                name: String::new(),
                base_url: self.upstream.base_url.clone(),
                upstream_model: upstream_model.clone(),
                weight: 1,
                provider: None,
                api_version: None,
                deployment_name: None,
                region: None,
                session_token: None,
                uses_global_pool: true,
                circuit: CircuitConfig::default(),
                request_timeout_secs: None,
                max_attempts: None,
                max_concurrency: None,
                max_context_tokens: None,
                provider_profile: None,
                model_profile: None,
                context_window_tokens: None,
                max_output_tokens: None,
                pool_id: IMPLICIT_DEPLOYMENT_ID.to_string(),
                alias_overrides: AliasOverrides::default(),
            }]
        })
    }

    /// Rate-limit configuration for an authenticated identity name
    /// (`master` uses `[auth].rate_limit`; client names use their
    /// entry). Absent means unlimited.
    pub fn rate_limit_for(&self, identity_name: &str) -> RateLimitConfig {
        if identity_name == "master" {
            return self.auth.rate_limit.unwrap_or_default();
        }
        self.auth
            .client_keys
            .iter()
            .find(|e| e.name == identity_name)
            .and_then(|e| e.rate_limit)
            .unwrap_or_default()
    }

    /// Cost budget (micro-USD) for an identity name; None = unlimited.
    pub fn budget_for(&self, identity_name: &str) -> Option<u64> {
        if identity_name == "master" {
            return self.auth.budget_usd_micro;
        }
        self.auth
            .client_keys
            .iter()
            .find(|e| e.name == identity_name)
            .and_then(|e| e.budget_usd_micro)
    }

    /// Selection strategy for an alias (default `weighted`).
    pub fn strategy_for(&self, alias: &str) -> SelectionStrategy {
        self.models
            .strategies
            .get(alias)
            .and_then(|s| SelectionStrategy::parse(s))
            .unwrap_or_default()
    }

    /// Whether prompt injection applies for a resolved upstream model name.
    /// Matches both legacy alias targets and explicit deployment models
    /// (ADR-0007: injection scope follows the resolved upstream model).
    pub fn should_inject(&self, resolved_model: &str) -> bool {
        self.prompt.inject.iter().any(|(alias, flag)| {
            *flag
                && (self
                    .models
                    .aliases
                    .get(alias)
                    .map(|m| m == resolved_model)
                    .unwrap_or(false)
                    || self
                        .models
                        .deployments
                        .get(alias)
                        .map(|deps| deps.iter().any(|d| d.upstream_model == resolved_model))
                        .unwrap_or(false))
        })
    }

    /// Reverse lookup: given an upstream model name, return the client alias.
    pub fn alias_for_upstream(&self, upstream_model: &str) -> Option<String> {
        self.models
            .aliases
            .iter()
            .find(|(_, v)| v.as_str() == upstream_model)
            .map(|(a, _)| a.clone())
    }
}

/// Minimal http(s) URL sanity check for the telemetry webhook
/// (scheme + non-empty host) — deliberately not a full URL parser.
fn is_valid_webhook_url(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    !host.is_empty() && !host.contains(char::is_whitespace)
}

/// Decode a 64-char hex SHA-256 into bytes; None when malformed
/// (validation rejects the entry in that case).
fn decode_sha256_hex(hex_str: &str) -> Option<[u8; 32]> {
    let bytes = hex::decode(hex_str.trim()).ok()?;
    let arr: [u8; 32] = bytes.try_into().ok()?;
    Some(arr)
}

/// Resolve one `env:VAR` reference in place. Non-reference values are left
/// untouched (plaintext back-compat). A reference to a missing/empty
/// variable is a hard error naming the variable only.
fn resolve_secret_ref(value: &mut SecretString) -> Result<(), ConfigError> {
    let Some(var) = value.expose().strip_prefix("env:") else {
        return Ok(());
    };
    let var = var.trim();
    if var.is_empty() {
        return Err(ConfigError::Validation(
            "env reference with empty variable name".into(),
        ));
    }
    match std::env::var(var) {
        Ok(v) if !v.trim().is_empty() => {
            *value = SecretString::new(v);
            Ok(())
        }
        _ => Err(ConfigError::Validation(format!(
            "environment variable {var} is not set or is empty (referenced by config)"
        ))),
    }
}

/// Runtime handle bundling config + shared pool state + HTTP client,
/// hot-swappable as one unit (reload-client change).
pub struct AppConfig {
    pub cfg: RwLock<Config>,
    pub pool: Arc<PoolState>,
    client: RwLock<reqwest::Client>,
    /// Per-client rate limiter state (rate-limiting change). Buckets
    /// for identities still present survive a swap; stale ones are
    /// pruned there.
    pub rate_limiter: Arc<crate::ratelimit::RateLimiter>,
    /// Usage aggregates (usage-store-budget change). Deliberately
    /// NOT rebuilt on swap: process-lifetime history survives reloads.
    pub usage_store: Arc<crate::usage::UsageStore>,
    /// Exact-match response cache (response-cache change). Rebuilt
    /// from the new config on swap only when its parameters changed
    /// is unnecessary — entries are keyed by deployment+body, and a
    /// reload simply keeps serving them; a disabled→enabled flip
    /// takes effect because lookups consult the live config.
    pub response_cache: Arc<crate::cache::ResponseCache>,
    /// Semantic (per-client) response cache (7c). Process-lifetime,
    /// like the exact cache; sized from `[cache].max_entries`.
    pub semantic_cache: Arc<crate::cache::SemanticCache>,
    /// Persistent share store (7e): file-backed snapshots that
    /// survive restarts. Not rebuilt on swap (directory comes from
    /// the startup config; a reload changing it takes effect on
    /// next restart — stated).
    pub share_store: Arc<crate::share::ShareStore>,
    /// Console login sessions (console-login): server-side map from
    /// session id to identity name. Process-lifetime (a restart
    /// logs everyone out, then they log in again) and NOT rebuilt
    /// on swap — sessions survive hot reloads.
    pub sessions: Arc<crate::auth::SessionStore>,
    /// Generic webhook exporter queue (telemetry-webhook change).
    /// The background task is spawned once by main at startup from
    /// `telemetry_receiver`; a URL added by reload takes effect on
    /// next restart (stated limitation in design).
    pub telemetry_queue: Arc<crate::telemetry::TelemetryQueue>,
    telemetry_receiver:
        std::sync::Mutex<Option<tokio::sync::mpsc::Receiver<crate::usage::UsageEvent>>>,
}

impl AppConfig {
    /// Build the paired config+pool+client state. Fails (without
    /// constructing anything) when the initial HTTP client cannot be
    /// built from `cfg` (e.g. an invalid proxy URL).
    pub fn new(cfg: Config) -> Result<Arc<AppConfig>, crate::BuildClientError> {
        let client = crate::build_client(&cfg)?;
        let pool = Arc::new(PoolState::new(&cfg));
        let cache_ttl = std::time::Duration::from_secs(cfg.cache.ttl_secs.max(1));
        let cache_max = cfg.cache.max_entries.max(1);
        let (tele_queue, tele_receiver) =
            crate::telemetry::TelemetryQueue::new(cfg.telemetry.queue_capacity.max(1));
        let share_dir = std::path::PathBuf::from(cfg.share.data_dir.clone());
        Ok(Arc::new(AppConfig {
            cfg: RwLock::new(cfg),
            pool,
            client: RwLock::new(client),
            rate_limiter: Arc::new(crate::ratelimit::RateLimiter::new()),
            usage_store: Arc::new(crate::usage::UsageStore::new()),
            response_cache: Arc::new(crate::cache::ResponseCache::new(cache_ttl, cache_max)),
            semantic_cache: Arc::new(crate::cache::SemanticCache::new(cache_max)),
            share_store: Arc::new(crate::share::ShareStore::new(share_dir)),
            sessions: Arc::new(crate::auth::SessionStore::new()),
            telemetry_queue: Arc::new(tele_queue),
            telemetry_receiver: std::sync::Mutex::new(Some(tele_receiver)),
        }))
    }

    /// Take the telemetry receiver once (called by main at startup to
    /// spawn the exporter task). Returns None on subsequent calls.
    pub fn take_telemetry_receiver(
        &self,
    ) -> Option<tokio::sync::mpsc::Receiver<crate::usage::UsageEvent>> {
        self.telemetry_receiver.lock().unwrap().take()
    }

    /// Snapshot of the currently active HTTP client (cheap clone;
    /// per-attempt snapshots mean in-flight work is never disturbed
    /// by a swap).
    pub async fn client(&self) -> reqwest::Client {
        self.client.read().await.clone()
    }

    /// Atomically replace the active config, rebuild the pool from it,
    /// and rebuild the HTTP client from it. The new client is built
    /// **before** anything is swapped: if the build fails, the entire
    /// reload is rejected and the previous config, pool, and client
    /// remain exactly as they were.
    pub async fn swap(&self, new_cfg: Config) -> Result<(), crate::BuildClientError> {
        let new_client = crate::build_client(&new_cfg)?;
        self.pool.rebuild(&new_cfg);
        // Prune rate-limit buckets for identities that no longer
        // exist; survivors keep their counters across the swap.
        {
            let mut keep: std::collections::HashSet<String> = std::collections::HashSet::new();
            keep.insert("master".to_string());
            for entry in &new_cfg.auth.client_keys {
                keep.insert(entry.name.clone());
            }
            self.rate_limiter.retain(&keep);
        }
        {
            let mut guard = self.cfg.write().await;
            *guard = new_cfg;
        }
        {
            let mut guard = self.client.write().await;
            *guard = new_client;
        }
        Ok(())
    }
}

/// Spawn background task watching the config file for hot-reload.
/// The watcher lives inside the spawned task and is dropped when the
/// shared shutdown flag flips (graceful-shutdown change), so watching
/// ends together with the process instead of outliving it.
pub async fn spawn_watcher(
    path: PathBuf,
    state: Arc<SharedState>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> Result<(), ConfigError> {
    let watch_path = path.clone();
    let closure_path = path;
    let mut watcher =
        notify::recommended_watcher(move |res: Result<notify::Event, notify::Error>| {
            if let Ok(event) = res {
                if matches!(
                    event.kind,
                    notify::EventKind::Modify(_) | notify::EventKind::Create(_)
                ) {
                    let cfg = Config::load(&closure_path);
                    let s = state.clone();
                    let path_for_task = closure_path.clone();
                    tokio::spawn(async move {
                        match cfg {
                            Ok(new_cfg) => match s.config.swap(new_cfg).await {
                                Ok(()) => {
                                    info!("config hot-reloaded from {}", path_for_task.display());
                                }
                                Err(e) => {
                                    error!("config reload rejected, keeping old config: {e}");
                                }
                            },
                            Err(e) => {
                                error!("config reload rejected, keeping old config: {e}");
                            }
                        }
                    });
                }
            }
        })
        .map_err(|e| ConfigError::Watch(e.to_string()))?;

    watcher
        .watch(&watch_path, notify::RecursiveMode::NonRecursive)
        .map_err(|e| ConfigError::Watch(e.to_string()))?;

    // Hold the watcher inside a task that ends on shutdown; dropping
    // the watcher (at task end) stops all monitoring.
    tokio::spawn(async move {
        let _watcher = watcher;
        crate::shutdown::wait_for_shutdown(&mut shutdown_rx).await;
        info!("config watcher stopping (shutdown)");
    });

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_applies() {
        let toml_in = r#"
[auth]
gateway_key = "k"
[pool]
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        assert_eq!(cfg.server.port, 8080);
        assert_eq!(cfg.server.body_limit_mb, 16);
        assert_eq!(cfg.upstream.base_url, "https://api.openai.com");
        assert_eq!(cfg.upstream.max_retries, 2);
        assert_eq!(cfg.health.probe_interval_secs, 30);
        assert!(cfg.prompt.system_prompt.expose().is_empty());
    }

    #[test]
    fn reject_empty_pool() {
        let toml_in = r#"
[auth]
gateway_key = "k"
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn reject_empty_gateway_key() {
        let toml_in = r#"
[auth]
gateway_key = "   "
[pool]
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn resolve_alias_and_inject_flag() {
        let toml_in = r#"
[auth]
gateway_key = "k"
[pool]
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
[models.aliases]
"vip-model" = "gpt-4o"
[prompt]
system_prompt = "op"
[prompt.inject]
"vip-model" = true
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        assert_eq!(cfg.resolve_model("vip-model").as_deref(), Some("gpt-4o"));
        assert_eq!(cfg.resolve_model("ghost"), None);
        assert!(cfg.should_inject("gpt-4o"));
        assert!(!cfg.should_inject("other-model"));
    }

    #[test]
    fn should_inject_matches_resolved_model() {
        let toml_in = r#"
[auth]
gateway_key = "k"
[pool]
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
[models.aliases]
"x" = "model-x"
"y" = "model-y"
[prompt.inject]
"x" = true
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        assert!(cfg.should_inject("model-x"));
        assert!(!cfg.should_inject("model-y"));
    }

    #[test]
    fn inject_flag_matches_alias_not_upstream_name() {
        // Inject keyed by alias; upstream name lookup must still work via alias map.
        let toml_in = r#"
[auth]
gateway_key = "k"
[pool]
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
[models.aliases]
"vip" = "gpt-4o-mini"
[prompt.inject]
"vip" = true
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        assert!(cfg.should_inject("gpt-4o-mini"));
    }

    #[test]
    fn parses_optional_upstream_proxy() {
        let toml_in = r#"
[auth]
gateway_key = "k"
[pool]
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
[upstream]
base_url = "https://api.openai.com"
proxy = { url = "http://127.0.0.1:8080", username = "user", password = "pass" }
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        let p = cfg.upstream.proxy.as_ref().unwrap();
        assert_eq!(p.url.as_deref(), Some("http://127.0.0.1:8080"));
        assert_eq!(p.username.as_deref(), Some("user"));
        assert_eq!(p.password.as_ref().map(|s| s.expose()), Some("pass"));
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn upstream_proxy_defaults_to_none() {
        let toml_in = r#"
[auth]
gateway_key = "k"
[pool]
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        assert!(cfg.upstream.proxy.is_none());
    }

    #[test]
    fn retry_timing_defaults_apply() {
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        assert_eq!(cfg.upstream.max_cooldown_secs, 1800);
        assert_eq!(cfg.upstream.retry_backoff_base_ms, 100);
        assert_eq!(cfg.upstream.retry_backoff_max_ms, 2000);
    }

    #[test]
    fn reject_invalid_retry_timing() {
        let base = |upstream_extra: &str| {
            let toml_in = format!(
                r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
[upstream]
{upstream_extra}
"#
            );
            let cfg: Config = toml::from_str(&toml_in).unwrap();
            cfg.validate()
        };
        assert!(base("max_cooldown_secs = 0").is_err());
        assert!(base("retry_backoff_base_ms = 0").is_err());
        assert!(base("retry_backoff_base_ms = 500\nretry_backoff_max_ms = 100").is_err());
        assert!(base("retry_backoff_base_ms = 100\nretry_backoff_max_ms = 100").is_ok());
        assert!(base("max_cooldown_secs = 3600").is_ok());
    }

    #[test]
    fn stream_heartbeat_default_and_validation() {
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        assert_eq!(cfg.upstream.stream_heartbeat_secs, 15);

        let zero = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
[upstream]
stream_heartbeat_secs = 0
"#;
        let cfg: Config = toml::from_str(zero).unwrap();
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn reject_zero_body_limit() {
        let toml_in = r#"
[server]
body_limit_mb = 0
[auth]
gateway_key = "k"
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        let err = cfg.validate().unwrap_err().to_string();
        assert!(err.contains("body_limit_mb"), "unexpected error: {err}");
    }

    #[test]
    fn reject_empty_pool_key_secret() {
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "a"
key = "   "
weight = 1
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn reject_empty_pool_key_name_and_duplicates() {
        let empty_name = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = ""
key = "sk-a"
weight = 1
"#;
        let cfg: Config = toml::from_str(empty_name).unwrap();
        assert!(cfg.validate().is_err());

        let dup = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
[[pool.keys]]
name = "a"
key = "sk-b"
weight = 1
"#;
        let cfg: Config = toml::from_str(dup).unwrap();
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn env_ref_resolves_all_secret_fields() {
        // SAFETY: tests run single-threaded per variable name used here.
        std::env::set_var("GW_TEST_GATEWAY_KEY", "env-gateway");
        std::env::set_var("GW_TEST_UPSTREAM_KEY", "env-upstream");
        std::env::set_var("GW_TEST_PROXY_PW", "env-proxy-pw");
        std::env::set_var("GW_TEST_PROMPT", "env-prompt");
        let toml_in = r#"
[auth]
gateway_key = "env:GW_TEST_GATEWAY_KEY"
[[pool.keys]]
name = "a"
key = "env:GW_TEST_UPSTREAM_KEY"
weight = 1
[upstream]
proxy = { url = "http://127.0.0.1:8080", username = "user", password = "env:GW_TEST_PROXY_PW" }
[prompt]
system_prompt = "env:GW_TEST_PROMPT"
"#;
        let mut cfg: Config = toml::from_str(toml_in).unwrap();
        cfg.resolve_env_refs().unwrap();
        assert_eq!(cfg.auth.gateway_key.expose(), "env-gateway");
        assert_eq!(cfg.pool.keys[0].key.expose(), "env-upstream");
        assert_eq!(
            cfg.upstream
                .proxy
                .as_ref()
                .unwrap()
                .password
                .as_ref()
                .unwrap()
                .expose(),
            "env-proxy-pw"
        );
        assert_eq!(cfg.prompt.system_prompt.expose(), "env-prompt");
        assert!(cfg.validate().is_ok());
        std::env::remove_var("GW_TEST_GATEWAY_KEY");
        std::env::remove_var("GW_TEST_UPSTREAM_KEY");
        std::env::remove_var("GW_TEST_PROXY_PW");
        std::env::remove_var("GW_TEST_PROMPT");
    }

    #[test]
    fn env_ref_missing_variable_rejects_load() {
        std::env::remove_var("GW_TEST_DEFINITELY_MISSING_9f27b");
        let toml_in = r#"
[auth]
gateway_key = "env:GW_TEST_DEFINITELY_MISSING_9f27b"
[[pool.keys]]
name = "a"
key = "sk-a"
weight = 1
"#;
        let mut cfg: Config = toml::from_str(toml_in).unwrap();
        let err = cfg.resolve_env_refs().unwrap_err().to_string();
        assert!(err.contains("GW_TEST_DEFINITELY_MISSING_9f27b"));
        // Error names the variable, never a value.
        assert!(!err.contains("env:"));
    }

    #[test]
    fn plaintext_values_pass_through_resolution() {
        let toml_in = r#"
[auth]
gateway_key = "plain-k"
[[pool.keys]]
name = "a"
key = "sk-plain"
weight = 1
"#;
        let mut cfg: Config = toml::from_str(toml_in).unwrap();
        cfg.resolve_env_refs().unwrap();
        assert_eq!(cfg.auth.gateway_key.expose(), "plain-k");
        assert_eq!(cfg.pool.keys[0].key.expose(), "sk-plain");
    }

    #[test]
    fn config_debug_never_contains_secrets() {
        let toml_in = r#"
[auth]
gateway_key = "sk-gateway-do-not-log"
[[pool.keys]]
name = "a"
key = "sk-pool-do-not-log"
weight = 1
[upstream]
proxy = { url = "http://127.0.0.1:8080", username = "user", password = "proxy-pw-do-not-log" }
[prompt]
system_prompt = "PROMPT-do-not-log"
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        let dbg = format!("{:?}", cfg);
        assert!(!dbg.contains("do-not-log"), "debug leaked a secret: {dbg}");
        assert!(dbg.contains("[REDACTED]"));
    }

    #[test]
    fn deployments_resolution_and_validation() {
        // Legacy-only config resolves to one implicit deployment.
        let cfg = cfg_with_key("a", "sk-a");
        let deps = cfg.deployments_for("a");
        assert!(deps.is_none());
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "a"
key = "sk-a"
[models.aliases]
"fast" = "gpt-4o-mini"
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        let deps = cfg.deployments_for("fast").unwrap();
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].id, IMPLICIT_DEPLOYMENT_ID);
        assert_eq!(deps[0].upstream_model, "gpt-4o-mini");
        assert!(deps[0].uses_global_pool);

        // Explicit deployments resolve in order with own keys flagged.
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "g"
key = "sk-g"
[models.deployments]
"fast" = [
  { name = "p1", base_url = "https://a.example", upstream_model = "m1", weight = 2, keys = [ { name = "k1", key = "sk-k1" } ] },
  { name = "p2", base_url = "https://b.example", upstream_model = "m2" },
]
"#;
        let mut cfg: Config = toml::from_str(toml_in).unwrap();
        cfg.resolve_env_refs().unwrap();
        assert!(cfg.validate().is_ok());
        let deps = cfg.deployments_for("fast").unwrap();
        assert_eq!(deps.len(), 2);
        assert_eq!(deps[0].id, "fast/p1");
        assert!(!deps[0].uses_global_pool);
        assert_eq!(deps[0].weight, 2);
        assert_eq!(deps[1].base_url, "https://b.example");
        assert!(deps[1].uses_global_pool);
        assert_eq!(deps[1].weight, 1);

        // Invalid shapes are rejected.
        for bad in [
            // empty list
            "[models.deployments]\n\"x\" = []\n",
            // duplicate name
            "[models.deployments]\n\"x\" = [ { name = \"a\", base_url = \"https://a\", upstream_model = \"m\" }, { name = \"a\", base_url = \"https://b\", upstream_model = \"m\" } ]\n",
            // weight 0
            "[models.deployments]\n\"x\" = [ { name = \"a\", base_url = \"https://a\", upstream_model = \"m\", weight = 0 } ]\n",
            // empty secret in deployment key
            "[models.deployments]\n\"x\" = [ { name = \"a\", base_url = \"https://a\", upstream_model = \"m\", keys = [ { name = \"k\", key = \"  \" } ] } ]\n",
            // empty base_url
            "[models.deployments]\n\"x\" = [ { name = \"a\", base_url = \"\", upstream_model = \"m\" } ]\n",
            // azure-adapter: URL-unsafe deployment_name (path separator)
            "[models.deployments]\n\"x\" = [ { name = \"a\", base_url = \"https://a\", upstream_model = \"m\", provider = \"azure\", deployment_name = \"a/b\" } ]\n",
            // azure-adapter: whitespace in api_version
            "[models.deployments]\n\"x\" = [ { name = \"a\", base_url = \"https://a\", upstream_model = \"m\", provider = \"azure\", api_version = \"2024 10\" } ]\n",
            // azure-adapter: empty api_version when set
            "[models.deployments]\n\"x\" = [ { name = \"a\", base_url = \"https://a\", upstream_model = \"m\", provider = \"azure\", api_version = \"\" } ]\n",
        ] {
            let toml_in = format!(
                "[auth]\ngateway_key = \"k\"\n[[pool.keys]]\nname = \"g\"\nkey = \"sk-g\"\n{bad}"
            );
            let cfg: Config = toml::from_str(&toml_in).unwrap();
            assert!(cfg.validate().is_err(), "must reject: {bad}");
        }
    }

    #[test]
    fn strategy_parsing_and_validation() {
        assert_eq!(
            SelectionStrategy::parse("weighted"),
            Some(SelectionStrategy::Weighted)
        );
        assert_eq!(
            SelectionStrategy::parse("round_robin"),
            Some(SelectionStrategy::RoundRobin)
        );
        assert_eq!(
            SelectionStrategy::parse("priority"),
            Some(SelectionStrategy::Priority)
        );
        assert_eq!(
            SelectionStrategy::parse("least_busy"),
            Some(SelectionStrategy::LeastBusy)
        );
        assert_eq!(
            SelectionStrategy::parse("lowest_latency"),
            Some(SelectionStrategy::LowestLatency)
        );
        assert_eq!(SelectionStrategy::parse("random"), None);
        // 6b: LeastBusy/LowestLatency now order by real metrics, so
        // no known strategy is a weighted fallback anymore.
        assert!(!SelectionStrategy::LeastBusy.is_weighted_fallback());
        assert!(!SelectionStrategy::LowestLatency.is_weighted_fallback());
        assert!(!SelectionStrategy::Weighted.is_weighted_fallback());

        // Unknown strategy name in config is rejected at validation.
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "a"
key = "sk-a"
[models.strategies]
"fast" = "teleport"
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn deployment_resilience_validation() {
        let wrap = |extra: &str| {
            let toml_in = format!(
                "[auth]\ngateway_key = \"k\"\n[[pool.keys]]\nname = \"g\"\nkey = \"sk-g\"\n[models.deployments]\n\"x\" = [ {{ name = \"a\", base_url = \"https://a\", upstream_model = \"m\"{extra} }} ]\n"
            );
            let cfg: Config = toml::from_str(&toml_in).unwrap();
            cfg.validate()
        };
        assert!(wrap(", circuit = { failure_threshold = 0, open_secs = 30 }").is_err());
        assert!(wrap(", circuit = { failure_threshold = 3, open_secs = 0 }").is_err());
        assert!(wrap(", request_timeout_secs = 0").is_err());
        assert!(wrap(", circuit = { failure_threshold = 3, open_secs = 10 }").is_ok());
        assert!(wrap(", request_timeout_secs = 45").is_ok());
        // Parsed values land on the resolved deployment.
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "g"
key = "sk-g"
[models.deployments]
"x" = [ { name = "a", base_url = "https://a", upstream_model = "m", circuit = { failure_threshold = 3, open_secs = 7 }, request_timeout_secs = 42 } ]
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        let deps = cfg.deployments_for("x").unwrap();
        assert_eq!(deps[0].circuit.failure_threshold, 3);
        assert_eq!(deps[0].circuit.open_secs, 7);
        assert_eq!(deps[0].request_timeout_secs, Some(42));
    }

    #[test]
    fn per_model_key_policy_validation() {
        let wrap = |extra: &str, key_extra: &str| {
            let toml_in = format!(
                "[auth]\ngateway_key = \"k\"\n[[pool.keys]]\nname = \"g\"\nkey = \"sk-g\"\n{key_extra}\n[models.deployments]\n\"x\" = [ {{ name = \"a\", base_url = \"https://a\", upstream_model = \"m\"{extra} }} ]\n"
            );
            let cfg: Config = toml::from_str(&toml_in).unwrap();
            cfg.validate()
        };
        assert!(wrap(", max_attempts = 0", "").is_err());
        assert!(wrap(", max_concurrency = 0", "").is_err());
        assert!(wrap(", max_context_tokens = 0", "").is_err());
        assert!(wrap(
            ", max_attempts = 3, max_concurrency = 2, max_context_tokens = 1000",
            ""
        )
        .is_ok());
        // Per-key concurrency 0 on the global pool entry is rejected.
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "g"
key = "sk-g"
max_concurrency = 0
"#;
        let cfg: Config = toml::from_str(toml_in).unwrap();
        assert!(cfg.validate().is_err());
    }

    fn cfg_with_key(name: &str, key: &str) -> Config {
        let toml_in = format!(
            r#"
[auth]
gateway_key = "k"
[pool]
[[pool.keys]]
name = "{name}"
key = "{key}"
weight = 1
"#
        );
        toml::from_str(&toml_in).unwrap()
    }

    #[tokio::test]
    async fn swap_replaces_config_and_resets_retirement() {
        let app = AppConfig::new(cfg_with_key("a", "sk-a")).unwrap();
        // Retire the only key.
        let hash = crate::util::key_hash("sk-a");
        app.pool.report(
            &hash,
            crate::pool::Outcome::AuthFailed,
            std::time::Duration::from_secs(1800),
        );
        assert!(app.pool.snapshot_stats().get("a").unwrap().2);

        // Hot-reload: swap to a config with a different key.
        let new_cfg = cfg_with_key("b", "sk-b");
        app.swap(new_cfg).await.unwrap();

        // Pool now reflects the new key set; old retirement state is gone.
        assert!(app.pool.snapshot_stats().contains_key("b"));
        assert!(!app.pool.snapshot_stats().contains_key("a"));
        let cfg = app.cfg.read().await;
        assert_eq!(cfg.pool.keys[0].name, "b");
    }

    #[tokio::test]
    async fn swap_with_invalid_proxy_rejects_and_keeps_old_state() {
        let app = AppConfig::new(cfg_with_key("a", "sk-a")).unwrap();
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "b"
key = "sk-b"
weight = 1
[upstream]
proxy = { url = "://not a valid proxy url" }
"#;
        let bad_cfg: Config = toml::from_str(toml_in).unwrap();
        let res = app.swap(bad_cfg).await;
        assert!(matches!(
            res,
            Err(crate::BuildClientError::InvalidProxyUrl { .. })
        ));
        // Nothing changed: old key set and old config remain active.
        assert!(app.pool.snapshot_stats().contains_key("a"));
        assert!(!app.pool.snapshot_stats().contains_key("b"));
        let cfg = app.cfg.read().await;
        assert_eq!(cfg.pool.keys[0].name, "a");
    }

    #[test]
    fn azure_fields_resolve_into_resolved_deployment() {
        // azure-adapter: api_version/deployment_name ride along from
        // the raw deployment into ResolvedDeployment untouched.
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "g"
key = "sk-g"
[models.deployments]
"az" = [
  { name = "main", provider = "azure", base_url = "https://res.openai.azure.com", upstream_model = "gpt-4o", api_version = "2025-01-01-preview", deployment_name = "my-dep", keys = [ { name = "k1", key = "sk-az" } ] },
]
"#;
        let mut cfg: Config = toml::from_str(toml_in).unwrap();
        cfg.resolve_env_refs().unwrap();
        assert!(cfg.validate().is_ok());
        let deps = cfg.deployments_for("az").unwrap();
        assert_eq!(deps[0].provider.as_deref(), Some("azure"));
        assert_eq!(deps[0].api_version.as_deref(), Some("2025-01-01-preview"));
        assert_eq!(deps[0].deployment_name.as_deref(), Some("my-dep"));
    }

    #[test]
    fn profile_chain_resolves_and_alias_shares_model() {
        // provider-model-alias (7a): one provider profile with two
        // keys, one model profile, two aliases — one via
        // alias_profiles only, one via an explicit deployment that
        // overrides base_url directly.
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "g"
key = "sk-g"

[providers.main]
base_url = "https://api.example.com"
keys = [
  { name = "k1", key = "sk-1" },
  { name = "k2", key = "sk-2" },
]

[models.profiles.gpt-x]
provider = "main"
upstream_model = "gpt-x-big"
context_window_tokens = 200000
max_output_tokens = 8192

[models.alias_profiles.fast]
model_profile = "gpt-x"
context_window_tokens = 128000

[models.alias_profiles.standard]
model_profile = "gpt-x"

[models.deployments]
"direct" = [
  { name = "d1", model_profile = "gpt-x", base_url = "https://direct.example.com" },
]
"#;
        let mut cfg: Config = toml::from_str(toml_in).unwrap();
        cfg.resolve_env_refs().unwrap();
        assert!(cfg.validate().is_ok(), "{:?}", cfg.validate());

        // Alias-profile-only alias: synthetic deployment from the
        // model profile, sharing the provider pool partition.
        let fast = cfg.deployments_for("fast").unwrap();
        assert_eq!(fast.len(), 1);
        assert_eq!(fast[0].base_url, "https://api.example.com");
        assert_eq!(fast[0].upstream_model, "gpt-x-big");
        assert_eq!(fast[0].context_window_tokens, Some(128000)); // alias override
        assert_eq!(fast[0].max_output_tokens, Some(8192));
        assert_eq!(fast[0].provider_profile.as_deref(), Some("main"));
        assert_eq!(fast[0].pool_id, "provider:main");
        assert!(!fast[0].uses_global_pool);

        // Same model, second alias: inherits the model default.
        let std_alias = cfg.deployments_for("standard").unwrap();
        assert_eq!(std_alias[0].context_window_tokens, Some(200000));
        assert_eq!(std_alias[0].pool_id, "provider:main");

        // Explicit deployment: direct base_url wins over profile.
        let direct = cfg.deployments_for("direct").unwrap();
        assert_eq!(direct[0].base_url, "https://direct.example.com");
        assert_eq!(direct[0].pool_id, "provider:main");

        // resolve_model sees profile-backed aliases too.
        assert_eq!(cfg.resolve_model("fast").as_deref(), Some("gpt-x-big"));

        // Unknown references are rejected at load.
        for bad in [
            "[models.profiles.m]\nprovider = \"ghost\"\nupstream_model = \"u\"\n",
            "[models.alias_profiles.a]\nmodel_profile = \"ghost\"\n",
            "[models.deployments]\n\"a\" = [ { name = \"d\", model_profile = \"ghost\", base_url = \"https://x\" } ]\n",
            "[models.deployments]\n\"a\" = [ { name = \"d\", provider_profile = \"ghost\", upstream_model = \"u\" } ]\n",
        ] {
            let toml_in = format!(
                "[auth]\ngateway_key = \"k\"\n[[pool.keys]]\nname = \"g\"\nkey = \"sk-g\"\n{bad}"
            );
            let cfg_bad: Config = toml::from_str(&toml_in).unwrap();
            assert!(cfg_bad.validate().is_err(), "must reject: {bad}");
        }

        // Zero context knobs are rejected when set.
        let bad = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "g"
key = "sk-g"
[providers.main]
base_url = "https://api.example.com"
[models.profiles.m]
provider = "main"
upstream_model = "u"
context_window_tokens = 0
"#;
        let cfg_bad: Config = toml::from_str(bad).unwrap();
        assert!(cfg_bad.validate().is_err());
    }

    #[test]
    fn multi_model_alias_fans_out_across_providers() {
        // multi-model-alias: one alias over two model profiles on
        // two different provider profiles (different dialects).
        let toml_in = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "g"
key = "sk-g"

[providers.openai-main]
base_url = "https://api.openai.com"
keys = [ { name = "ko", key = "sk-oai" } ]

[providers.anth]
base_url = "https://api.anthropic.com"
provider = "anthropic"
keys = [ { name = "ka", key = "sk-ant" } ]

[models.profiles.gpt-x]
provider = "openai-main"
upstream_model = "gpt-x-big"
context_window_tokens = 200000

[models.profiles.claude-y]
provider = "anth"
upstream_model = "claude-y-sonnet"
context_window_tokens = 180000

[models.alias_profiles.fast]
model_profiles = ["gpt-x", "claude-y"]
context_window_tokens = 100000
"#;
        let mut cfg: Config = toml::from_str(toml_in).unwrap();
        cfg.resolve_env_refs().unwrap();
        assert!(cfg.validate().is_ok(), "{:?}", cfg.validate());

        let deps = cfg.deployments_for("fast").unwrap();
        assert_eq!(deps.len(), 2, "one synthetic deployment per profile");
        // Order follows the list; dialects differ per deployment.
        assert_eq!(deps[0].name, "gpt-x");
        assert_eq!(deps[0].upstream_model, "gpt-x-big");
        assert_eq!(deps[0].provider_profile.as_deref(), Some("openai-main"));
        assert_eq!(deps[0].pool_id, "provider:openai-main");
        assert_eq!(deps[1].name, "claude-y");
        assert_eq!(deps[1].upstream_model, "claude-y-sonnet");
        assert_eq!(deps[1].provider.as_deref(), Some("anthropic"));
        assert_eq!(deps[1].pool_id, "provider:anth");
        // Alias overrides (context 100000) apply uniformly to both.
        assert_eq!(deps[0].context_window_tokens, Some(100000));
        assert_eq!(deps[1].context_window_tokens, Some(100000));

        // Ambiguous and malformed declarations are rejected.
        for bad in [
            // both forms at once
            "[models.alias_profiles.a]\nmodel_profile = \"gpt-x\"\nmodel_profiles = [\"gpt-x\"]\n",
            // empty list
            "[models.alias_profiles.a]\nmodel_profiles = []\n",
            // duplicate entry
            "[models.alias_profiles.a]\nmodel_profiles = [\"gpt-x\", \"gpt-x\"]\n",
            // unknown profile inside the list
            "[models.alias_profiles.a]\nmodel_profiles = [\"gpt-x\", \"ghost\"]\n",
        ] {
            let prefix = r#"
[auth]
gateway_key = "k"
[[pool.keys]]
name = "g"
key = "sk-g"
[providers.main]
base_url = "https://api.example.com"
keys = [ { name = "k1", key = "sk-1" } ]
[models.profiles.gpt-x]
provider = "main"
upstream_model = "gpt-x-big"
"#;
            let toml_bad = format!("{prefix}{bad}");
            let cfg_bad: Config = toml::from_str(&toml_bad).unwrap();
            assert!(cfg_bad.validate().is_err(), "must reject: {bad}");
        }
    }
}
