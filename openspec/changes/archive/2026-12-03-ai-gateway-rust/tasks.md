# Tasks

## 1. Scaffolding & Dependencies

- [x] 1.1 Create `Cargo.toml` for the `gateway` binary crate with edition 2021 and dependencies (axum 0.8, tokio full, reqwest 0.12 with rustls-tls, serde/serde_json, toml, tracing, tracing-subscriber, rand, dashmap, notify, async-stream, tokio-util, tower-http) and verify `cargo build` compiles the empty crate
- [x] 1.2 Add `config.toml` example at repo root with `[pool]`, `[models.aliases]` (single alias + injected flag), `[prompt]`, `[upstream]`, `[auth]`, `[health]` sections and verify the file parses with `cargo run -- --print-config` (or a smoke test reading it)

## 2. Config Module

- [x] 2.1 Implement `config.rs` structs and `load(path)` with serde/toml deserialization and validation (reject empty pool, empty gateway key, malformed alias) and verify `cargo test config` covers valid + invalid TOML fixtures
- [x] 2.2 Implement atomic `Arc<Config>` hot-reload watcher using `notify` that validates before swap, keeps last-good on malformed reload, and resets pool retirements after a successful swap; verify a unit test triggers a file write and asserts state swap + retirement reset

## 3. Key Pool

- [x] 3.1 Implement `pool.rs` with `DashMap<KeyHash, KeyState>` including weight, `next_allowed_at`, `retired_until`, and a weighted-random `select()` that excludes keys in cooldown/retire windows; verify weighted-random unit test with seeded RNG within Â±5% of expected distribution over 10k draws
- [x] 3.2 Implement cooldown marking on 429 (exponential 60/120/240/300 s cap, reset on success) and long retirement on 401/402/403 (30 min), plus `popped`-put-aside selection that never holds a lock across an upstream call; verify unit tests assert backoff escalation, reset-on-success, and retirement clearing on reload

## 4. Prompt Injection & Alias Resolution

- [x] 4.1 Implement `prompt.rs` `resolve_model(alias) -> Result<upstream_model>` rejecting unknown aliases with a 400 error type, plus `merge_prompt(messages, prompt)` that appends to the first system message or inserts at index 0 and no-ops on empty prompt; verify unit tests cover insert, append, empty-prompt, and unknown-alias paths
- [x] 4.2 Implement per-model injection gating (inject only when the resolved model's `inject` flag is true) and verify a unit test with two aliases (one flagged, one not) asserts only the flagged one gets modified messages

## 5. Proxy Routing & Handlers

- [x] 5.1 Implement `proxy.rs` chat-completions handler: authenticate gateway key, resolve alias, buffer + validate JSON body, run up-to-3-attempt retry loop (429/401/402/403 rotate with cooldown/retire marking, 5xx/timeout same-key backoff+jitter retry, 400/404/422 fail-fast), forward via shared `reqwest::Client`, return 503 when pool exhausted; verify integration test with in-process fake upstream asserts rotation on 429 and fail-fast on 400
- [x] 5.2 Implement `GET /v1/models` handler (return configured alias list) and `GET /healthz` unauthenticated returning `ok`; verify integration tests assert models returns aliases and healthz returns 200 without auth
- [x] 5.3 Implement streaming relay: for `stream:true`, forward request, stream response body with per-`data:`-line model-field rewrite back to the alpha alias, pass malformed chunks through untouched, preserve `Content-Type: text/event-stream`; verify integration test with fake SSE upstream asserts model rewrite per chunk and untouched malformed line

## 6. Server Wiring & Integration

- [x] 6.1 Wire `main.rs` with tokio runtime, `tracing_subscriber` init, router assembly (auth layer, body limit 16 MiB, `/v1/chat/completions`, `/v1/models`, `/healthz`), shared `reqwest::Client` construction with 10s connect / 120s request timeouts, and health probe spawn; verify crate runs and binds on configured port with `cargo run`
- [x] 6.2 Add end-to-end integration test with a fake upstream that exercises: prompt merge visible upstream, model alias rewrite on non-streaming response, 429 rotation to a healthy key, 503 on empty pool, and healthz; verify `cargo test -- --test-threads=1` (tests share a port) passes
- [x] 6.3 Run `cargo clippy -- -D warnings` and `cargo fmt --check` on the crate and verify both pass cleanly

## Workflow follow-up

- After implementation review, run the fake-upstream integration suite, then `cargo build --release` to produce the deployable binary.
- Archive the change once implementation satisfies the specs and design.

