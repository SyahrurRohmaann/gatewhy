# Design

## Context

See `proposal.md` — Why. Greenfield Rust crate at repo root. Environment: Windows x86_64-msvc, Rust 1.98 stable, MSVC toolchain. Constraints locked: OpenAI-compatible upstream only; key pool with weighted-random + failover; prompt injection by model alias; SSE byte passthrough with model-field rewrite; TOML config hot-reload; minimal scope (no dashboard/DB/per-tenant limiting).

## Goals / Non-Goals

**Goals:**
- Single lightweight binary serving `POST /v1/chat/completions`, `GET /v1/models`, `GET /healthz`.
- Key selection never holds a lock across an upstream HTTP round-trip (no head-of-line blocking on pool).
- Streaming responses relayed with zero buffering of the whole body; only per-chunk `model` field rewrite.
- Config reload atomic and non-disruptive; malformed reload keeps last-good config.
- Deterministic failure semantics: 429/401/402/403 rotate; 5xx retry same pool; 4xx fail-fast.

**Non-Goals:**
- Multi-provider wire-format translation (Anthropic/Gemini). Single OpenAI-compatible surface.
- Request rate limiting per tenant (only per-key cooldown from the pool).
- Reqwest discovery of new upstream capabilities; request passthrough of unknown fields is enough.
- Persistent audit logging (SQLite/DB), dashboards, admin API.

## Decisions

### 1. Module layout — single binary crate
```
gateway/
├── Cargo.toml
├── src/
│   ├── main.rs        # tokio entrypoint, wire up layers + router, spawn health probe
│   ├── config.rs      # TOML structs (serde), load/parse, validate, parse-time defaults
│   ├── pool.rs        # KeyPool: DashMap<KeyHash, KeyState> + weighted-random select
│   ├── prompt.rs      # system-prompt merge/insert, alias→upstream resolution
│   ├── proxy.rs       # handlers: forward chat, models list, healthz
│   └── health.rs      # background re-enable probe (tokio interval)
```
One crate, five modules. **Alternative considered:** 11-crate workspace (Vibe Router style) — rejected: overkill for single-model minimal scope; flat modules keep the seam cheap to expand later.

### 2. Weighted-random selection + key state — DashMap, no cross-call lock
- `pool.rs` owns `Arc<DashMap<String, KeyState>>` where key is the SHA-256 (first 16 hex) of the upstream key; `KeyState { retries: u8, next_allowed_at: Instant, retired_until: Option<Instant>, weight: u32 }`.
- Selection: snapshot healthy keys (not in cooldown/retire window) into a small Vec, weighted-sample via cumulative weight + `rand::Rng::gen_range`, pop the winner **from the pool map** (put it aside) so it is excluded during the upstream call; reinsert with `next_allowed_at = now` on success/fail-fast, or set cooldown/retire on 429/401.
  - This avoids holding any lock during the network call. **Alternative:** `Mutex<Vec<Key>>` with lock acquire/release — simpler but reintroduces contention; DashMap + pop-put-aside wins for the concurrency requirement.
- Randomized selection seeded per-request; weight distribution verified by unit test with a fixed RNG seed (statistical ±5% over 10k draws).

### 3. Failover budget — retry loop in `proxy.rs`
Per-request retry loop, max 3 upstream attempts total:
- Try #1: pick weighted-random healthy key (or weighted sample).
- On 429 → apply cooldown (exp: 60/120/240/300 s cap), remove key, loop to next attempt with rotation.
- On 401/402/403 → apply 30-min retire, remove key, loop.
- On 5xx/timeout → **same attempt counts**: retry immediately same key with exponential backoff+jitter up to 2 retries, then rotate.
- On 400/404/422 → return upstream error immediately (no rotation).
- All keys exhausted → return `503` (pool exhausted) or the last observed auth status (401/403) per spec.
`retry_count` is tracked on the local retry loop, and per-key `KeyState.retries` is reset on any success.

### 4. SSE streaming — pass-through + line-scoped model rewrite
- Request body: fully buffered (chat bodies are small; `tower-http` `RequestBodyLimitLayer` set to 16 MiB).
- Response: read upstream body as `async_stream`; use `tokio_util::codec::LinesCodec` (or manual `split_ascii_whitespace`-free byte scanning of `\n`) so we only look at each `data:` line.
- For each line that starts with `data: {`, if model rewrite is on, deserialize that **single line** to `serde_json::Value`, replace `.model`, re-serialize, emit. Malformed/non-JSON lines pass through untouched (spec: never corrupt stream).
- Non-chat/`stream:false`: pass whole `Bytes` body through `reqwest` → `axum::body::Body::from(bytes)` with `Content-Type` preserved.

### 5. reqwest client — shared, pooled, timeouts
- Single `Arc<reqwest::Client>` with `ConnectionPoolIdleTimeout`, `rustls` (native certs, Windows), `connect_timeout: 10s`, `timeout` on total request 120s, `read_timeout` none (streaming needs open-ended). Built once at startup.

### 6. Config hot-reload — notify + Arc swap
- `config.rs` owns `Arc<Config>`; reload vector: notify (Windows via `readdirchanges` backend) watches file; on event, `std::fs::read_to_string` + `toml::from_str` + `validate()`. On success, `state.config.store(new_arc)`. On failure, log and keep old.
- Validation before swap (empty pool, empty gateway key → reject). Retirement map reset on reload (`pool.reset_retirements()`).

### 7. Test strategy — fake upstream, no real key
- Dev-depend on `tokio` + `axum` test router: spawn an in-process fake OpenAI server (responds 429/401/200/SSE per route) and point the gateway at `http://127.0.0.1:<port>` via config override. Tests assert: merge happened (fake upstream echoes received body), rotation on 429, model rewrite on streaming chunk, 503 when pool empty, healthz unauth.

## Risks / Trade-offs

- **Weighted-random sampling over Vec copy per request** → pool sizes are tiny (<50 keys); Vec snapshot is microseconds. No mitigation needed beyond a `SmallVec`.
- **Buffering request body (16 MiB)** → chat bodies are <1 MiB in practice; re-streaming request bodies would complicate prompt insertion. Acceptable.
- **SSE line-scan deserializes each chunk** → per-chunk JSON parse is small; for very high throughput, the `Value` round-trip is per-chunk not per-token. Fine for gateway scale.
- **429-cooldown could hammer a healthy-but-throttled key repeatedly if weights favor it** → cooldown removes key from selection entirely for its window; weighted-random re-balances across the rest.
- **Retirement reset on reload may re-admit a genuinely revoked key** → next 401 re-retires it within one request; acceptable.

## Migration Plan

Greenfield: `cargo new gateway`, implement modules, wire router, add integration tests, `cargo test`, then `cargo build --release`. No existing deployment to migrate. **Rollback:** binary is self-contained; rollback = stop process, revert to previous binary.

## Open Questions

None that change specs/approach. Deferred implementation detail: exact default gateway port (8080) and whether TLS termination is in-scope for the client-facing side (initially plain HTTP bound to 127.0.0.1:8080; reverse-proxy TLS from a load balancer if needed later).
