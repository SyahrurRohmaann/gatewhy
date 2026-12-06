# config Specification

## Purpose

Memuat dan memvalidasi konfigurasi runtime gateway — kumpulan kunci, bobot, upstream, prompt tambahan, kunci otentikasi, dan interval probe — dari file TOML, termasuk reload hangat dan penolakan konfigurasi rusak tanpa mengganggu proses berjalan.

## Requirements

### Requirement: TOML configuration load
The system SHALL load configuration from a TOML file at startup, and SHALL fail to start with a clear error message when the file is missing or invalid.

#### Scenario: Valid config at startup
- **WHEN** the gateway starts with a well-formed TOML config
- **THEN** the gateway binds its listener and begins serving

#### Scenario: Invalid config at startup
- **WHEN** the gateway starts with a malformed TOML file
- **THEN** the gateway exits with a non-zero code and an error message naming the offending field

### Requirement: Configuration validation
The system SHALL reject a configuration containing at least one of the following at load or reload time: a key pool with zero keys, a gateway key that is empty, or a malformed alias mapping.

#### Scenario: Empty key pool
- **WHEN** the pool section declares no keys
- **THEN** the configuration is rejected at startup

#### Scenario: Empty gateway key
- **WHEN** the gateway key is empty or whitespace
- **THEN** the configuration is rejected at startup

### Requirement: Body size limit from active config
The system SHALL enforce `[server].body_limit_mb` (in MiB) as the single body-size limit for chat-completion requests, read from the active config for each request so that a hot-reloaded value takes effect without restart.

#### Scenario: Valid configuration
- **WHEN** `body_limit_mb` is 16 or greater
- **THEN** the configuration passes validation

#### Scenario: Zero limit rejected
- **WHEN** `body_limit_mb` is 0
- **THEN** validation rejects the configuration with an error, and on reload the previous config remains active

#### Scenario: Raised limit applies after reload
- **WHEN** a request body previously exceeded the limit and the operator hot-reloads a config with a larger `body_limit_mb`
- **THEN** the same request body is accepted by the body-limit check (and proceeds to normal request handling)

### Requirement: Hot reload
The system SHALL watch the configuration file and SHALL atomically apply a new configuration when the file changes, without restarting the process or interrupting in-flight requests. The watcher SHALL stop when the process shutdown signal fires. A valid reload SHALL also rebuild the upstream HTTP client so that `[upstream]` proxy and timeout changes take effect without a restart; if building the new client fails, the entire reload SHALL be rejected and the previous configuration and client SHALL remain active.

#### Scenario: Config file changed
- **WHEN** the config file is edited and saved
- **THEN** subsequent requests observe the new pool, prompt, aliases, and gateway key without a restart

#### Scenario: Malformed reload keeps old config
- **WHEN** the config file is saved with invalid content
- **THEN** the previous valid configuration continues to serve and the system logs the reload error

#### Scenario: Watcher stops with the process
- **WHEN** process shutdown is triggered
- **THEN** config watching ends together with serving, rather than continuing as a detached task

#### Scenario: Client rebuild failure rejects reload
- **WHEN** a reloaded config contains an invalid `[upstream.proxy].url`
- **THEN** the reload is rejected as a whole, the previous configuration and HTTP client remain active, and subsequent requests behave exactly as before the reload attempt

#### Scenario: Timeout change applies without restart
- **WHEN** a valid reload changes `[upstream].request_timeout_secs`
- **THEN** subsequent requests use the new timeout without a process restart

### Requirement: Runtime state reset on reload
The system SHALL reset per-key retirement state on configuration reload, so retired keys are re-evaluated against the new configuration.

#### Scenario: Reload clears retirement
- **WHEN** a key is retired and the config is reloaded
- **THEN** the key becomes eligible for selection again, subject to the new configuration

### Requirement: Operator prompt configuration
The system SHALL read the operator system prompt and the per-model injection flag from configuration, and SHALL distinguish an explicitly empty prompt from an absent one.

#### Scenario: Prompt present
- **WHEN** the config defines a non-empty `system_prompt`
- **THEN** the prompt is merged into flagged models' requests as specified by the prompt-injection capability

#### Scenario: Prompt absent or empty
- **WHEN** the config omits the prompt or sets it empty
- **THEN** injection is disabled and requests are forwarded unchanged

### Requirement: Streaming heartbeat configuration
The system SHALL accept `[upstream].stream_heartbeat_secs` with default 15 and SHALL reject a value of 0.

#### Scenario: Default applies
- **WHEN** the key is absent
- **THEN** a 15-second heartbeat interval is used

#### Scenario: Zero rejected
- **WHEN** `stream_heartbeat_secs` is 0
- **THEN** the configuration is rejected at load, and on reload the previous config remains active

### Requirement: Retry timing configuration
The system SHALL accept `[upstream].max_cooldown_secs`, `[upstream].retry_backoff_base_ms`, and `[upstream].retry_backoff_max_ms` with defaults 1800, 100, and 2000 respectively, and SHALL reject configurations where `max_cooldown_secs` or `retry_backoff_base_ms` is 0, or where `retry_backoff_max_ms` is smaller than `retry_backoff_base_ms`.

#### Scenario: Defaults apply
- **WHEN** the new keys are absent from the config
- **THEN** values 1800 / 100 / 2000 are used

#### Scenario: Invalid relation rejected
- **WHEN** `retry_backoff_max_ms` is smaller than `retry_backoff_base_ms`
- **THEN** the configuration is rejected at load, and on reload the previous config remains active

### Requirement: Operational artifacts do not change runtime configuration semantics
The system SHALL keep configuration loading, validation, and hot-reload semantics unchanged by automation artifacts; container and CI artifacts SHALL interact with configuration only by supplying the same TOML file and environment variables the binary already understands.

#### Scenario: Container supplies config by mount and env
- **WHEN** the gateway runs in its container image
- **THEN** it reads the mounted TOML file and resolves `env:VAR` references from the container environment exactly as a local binary does

### Requirement: Per-alias deployments configuration
The system SHALL accept `[models.deployments]` mapping an alias to a non-empty list of deployments, each with `name`, a resolved `base_url` and `upstream_model` (set directly or inherited from referenced profiles), optional `weight` (default 1), optional `provider` label, and optional per-deployment `keys`. An alias without an explicit deployments entry SHALL resolve to exactly one implicit deployment using the global `[upstream]` base_url, the legacy alias target model, and the global key pool.

### Requirement: Provider, model, and alias profiles
The system SHALL accept `[providers.<name>]` (shared `base_url`, dialect `provider`, key pool and dialect fields), `[models.profiles.<name>]` (`provider` naming a provider profile, `upstream_model`, `context_window_tokens`, `max_output_tokens`), and `[models.alias_profiles.<alias>]` (`model_profile` plus per-alias overrides: injection flag and system prompt, client allowlist, sampling parameter defaults/maximums, streaming/tools switches, auto-compact settings, and semantic-cache settings). An alias profile MAY instead set `model_profiles` to a non-empty list of model profile names; the alias then resolves to one synthetic deployment per listed profile, in list order, all sharing the alias's overrides. Setting both `model_profile` and `model_profiles` on one alias SHALL be rejected, as shall an empty list, empty or duplicate entries, and unknown profile names anywhere in the list. A deployment MAY reference `provider_profile` and/or `model_profile`; fields set directly on the deployment win over profile values. Unknown profile references, duplicate profile/key names, zero values in set context knobs, empty client allowlists, `keep_recent_turns` of 0, a semantic similarity outside (0, 1], and a semantic TTL of 0 SHALL be rejected at load. Legacy `[models.aliases]` and `[models.deployments]` forms SHALL keep their exact previous meaning.

#### Scenario: One alias over models from two providers
- **WHEN** an alias profile lists `model_profiles = ["gpt-x", "claude-y"]` whose profiles sit on different provider profiles
- **THEN** the alias resolves to two deployments (one per profile, in list order) whose dialects may differ

#### Scenario: Conflicting model fields rejected
- **WHEN** an alias profile sets both `model_profile` and `model_profiles`
- **THEN** the configuration is rejected at load

#### Scenario: Invalid semantic similarity rejected
- **WHEN** an alias profile sets `semantic_similarity` above 1.0
- **THEN** the configuration is rejected at load

#### Scenario: Empty client allowlist rejected
- **WHEN** an alias profile sets `allowed_client_names` to an empty list
- **THEN** the configuration is rejected at load

#### Scenario: Same model exposed as two aliases from one profile
- **WHEN** two alias profiles point at the same model profile
- **THEN** both aliases resolve to deployments with that profile's upstream model and defaults

#### Scenario: Deployment field wins over profile
- **WHEN** a deployment sets `base_url` directly while referencing a provider profile
- **THEN** the deployment's own `base_url` is used for that deployment

#### Scenario: Unknown profile reference rejected
- **WHEN** a model profile names a provider profile that is not defined
- **THEN** the config is rejected at load and the previous config stays active

#### Scenario: Legacy config unchanged
- **WHEN** only `[models.aliases]` and `[[pool.keys]]` are configured
- **THEN** every alias resolves to one implicit deployment and behavior is identical to before this change

#### Scenario: Explicit deployments validated
- **WHEN** a deployments entry is empty, has a duplicate deployment name, an empty base_url or upstream_model, weight 0, or a key with an empty secret or duplicate name within that deployment
- **THEN** the configuration is rejected at load, and on reload the previous configuration remains active

### Requirement: Share store configuration
The system SHALL accept `[share].data_dir` (default `./shares`) naming the directory holding one JSON file per share. The directory SHALL be created on first write.

#### Scenario: Default location
- **WHEN** no `[share]` section is configured
- **THEN** shares are stored under `./shares` relative to the working directory

### Requirement: Per-alias selection strategy configuration
The system SHALL accept `[models.strategies]` mapping an alias to one of `weighted` (default), `round_robin`, `priority`, `least_busy`, or `lowest_latency`, and SHALL reject unknown strategy names at load (keeping the previous config on reload).

#### Scenario: Unknown strategy rejected
- **WHEN** a strategy value is not one of the known names
- **THEN** the configuration is rejected

#### Scenario: Default strategy
- **WHEN** an alias has no strategy entry
- **THEN** `weighted` selection is used for its deployments

### Requirement: Per-deployment resilience configuration
The system SHALL accept optional per-deployment `circuit = { failure_threshold, open_secs }` and `request_timeout_secs` / `connect_timeout_secs` overrides, rejecting zero values for any of them. Absent overrides use defaults (threshold 5, open 30s) and the global `[upstream]` timeouts.

#### Scenario: Invalid breaker values rejected
- **WHEN** a deployment sets `failure_threshold = 0` or `open_secs = 0`
- **THEN** the configuration is rejected at load, keeping the previous config on reload

#### Scenario: Request timeout override applies
- **WHEN** a deployment sets `request_timeout_secs` smaller than the global value
- **THEN** requests forwarded to that deployment observe the smaller timeout

### Requirement: Per-deployment policy knobs
The system SHALL accept optional per-deployment `max_attempts`, `max_concurrency`, and `max_context_tokens`, and optional per-key `max_concurrency`, rejecting zero values for any of them at load (previous config remains on reload). Absent knobs SHALL mean unlimited / global defaults, preserving current behavior.

#### Scenario: Zero knob rejected
- **WHEN** any of the new knobs is set to 0
- **THEN** the configuration is rejected

#### Scenario: Absent knobs keep legacy behavior
- **WHEN** none of the new knobs is set
- **THEN** attempts, concurrency, and context behave exactly as before this change

### Requirement: Per-client keys in configuration
The system SHALL accept `[[auth.client_keys]]` entries with a unique non-empty `name`, exactly one credential source (`key_hash` as SHA-256 hex, or `key_env` as an `env:VAR` reference resolved at load), optional `allowed_models`, and optional `expires_at` (unix seconds). Entries violating these rules SHALL be rejected at load, keeping the previous config on reload.

#### Scenario: Valid client key accepted
- **WHEN** an entry has a name, one credential source, and valid optional fields
- **THEN** the configuration loads and the key is usable

#### Scenario: Ambiguous credential rejected
- **WHEN** an entry sets both or neither of key_hash/key_env
- **THEN** the configuration is rejected

### Requirement: Per-client rate limit configuration
The system SHALL accept optional `rate_limit = { requests_per_minute?, tokens_per_minute?, max_concurrency? }` on each client key and on the master `[auth]` section, rejecting zero values. Absent limits SHALL mean unlimited.

#### Scenario: Invalid limit rejected
- **WHEN** any configured limit is 0
- **THEN** the configuration is rejected at load, keeping the previous config on reload

#### Scenario: Absent means unlimited
- **WHEN** no rate limit is configured for an identity
- **THEN** its requests are never rate-limited by this mechanism

### Requirement: Pricing and budget configuration
The system SHALL accept `[pricing]` entries mapping an upstream model name to `{ prompt_per_1k_micro_usd, completion_per_1k_micro_usd }`, and optional `budget_usd_micro` on the master `[auth]` section and per client key, rejecting a zero budget. Models without a pricing entry SHALL be recorded as unpriced (cost 0).

#### Scenario: Zero budget rejected
- **WHEN** `budget_usd_micro` is 0
- **THEN** the configuration is rejected at load, keeping the previous config on reload

#### Scenario: Unpriced model allowed
- **WHEN** requests use a model with no pricing entry and no budget is set
- **THEN** usage is recorded with cost 0 and an unpriced marker

### Requirement: Programmatic config mutation via swap
The system SHALL apply every Admin API mutation by cloning the active configuration, modifying it, validating it, and swapping it in through the same atomic path as file hot-reload; a mutation that fails validation or client construction SHALL leave the entire previous configuration active.

#### Scenario: Invalid mutation rejected atomically
- **WHEN** an admin mutation would produce an invalid configuration
- **THEN** the previous configuration remains fully active and the error is returned structured

### Requirement: Response cache configuration
The system SHALL accept `[cache] { enabled (default false), ttl_secs (default 300), max_entries (default 1024) }`, rejecting zero ttl_entries values (ttl_secs/max_entries must be at least 1 when set). When disabled, behavior SHALL be exactly as before this change.

#### Scenario: Disabled by default
- **WHEN** `[cache]` is absent
- **THEN** no response is ever served from cache and no `x-cache` header is added

#### Scenario: Invalid zero rejected
- **WHEN** `ttl_secs` or `max_entries` is 0
- **THEN** the configuration is rejected at load, keeping the previous config on reload

### Requirement: Per-client IP allowlist configuration
The system SHALL accept optional `allowed_ips` (list of IPs or CIDRs, v4/v6) per client key, rejecting unparsable entries at load (previous config remains on reload). Absent means any source address is accepted, as before.

#### Scenario: Invalid CIDR rejected
- **WHEN** an `allowed_ips` entry cannot be parsed as IP or CIDR
- **THEN** the configuration is rejected

#### Scenario: Absent means unrestricted
- **WHEN** a client key has no `allowed_ips`
- **THEN** requests from any source address are accepted as before

### Requirement: Per-client tenancy labels
The system SHALL accept optional `org`, `team`, and `role` (`admin` | `member` | `viewer`, default `member`) per client key, rejecting unknown role values at load (previous config remains on reload). The master gateway key acts as role `master` above all.

#### Scenario: Unknown role rejected
- **WHEN** a client key sets a role outside the known set
- **THEN** the configuration is rejected

#### Scenario: Defaults preserve behavior
- **WHEN** org/team/role are absent
- **THEN** the identity behaves as a plain member key, exactly as before

### Requirement: Optional upstream proxy

The gateway MUST support an optional [upstream].proxy section with url (http/https/socks5) plus optional username and password for HTTP basic auth.

#### Scenario: Proxy configured routes all upstream traffic

- **GIVEN** a config with proxy set
- **WHEN** the gateway forwards an upstream request
- **THEN** the request routes through the configured proxy

#### Scenario: No proxy configured connects directly

- **GIVEN** a config without proxy
- **WHEN** the gateway forwards an upstream request
- **THEN** the request connects directly to the upstream
