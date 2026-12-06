# proxy-routing Specification

## Purpose

Menangani siklus hidup reverse proxy HTTP untuk API OpenAI-compatible: autentikasi klien, penerusan request, streaming dan non-streaming, pelestarian status dan header upstream, serta endpoint health. Ini adalah permukaan komunikasi antara klien dan gateway.

## Requirements

### Requirement: Gateway authentication
The system SHALL require a client to present `Authorization: Bearer <gateway-key>` on chat-completions and models endpoints, and SHALL return HTTP 401 when the token is missing or does not match the configured gateway key.

#### Scenario: Valid gateway key
- **WHEN** a client sends a valid gateway key on the chat-completions endpoint
- **THEN** the request proceeds to upstream routing

#### Scenario: Missing or wrong key
- **WHEN** a client sends no Authorization header or a mismatched key
- **THEN** the system returns HTTP 401 with a JSON error body and does not contact upstream

### Requirement: Health endpoint unauthenticated
The system SHALL expose `GET /healthz` without authentication and SHALL return HTTP 200 with body `ok` when the process is serving.

#### Scenario: Health check
- **WHEN** any client calls GET /healthz
- **THEN** the system returns HTTP 200 with body `ok`

### Requirement: Model alias resolution
The system SHALL resolve a client-supplied model name through the configured alias map before routing, and SHALL reject an unknown alias with HTTP 400.

#### Scenario: Known alias
- **WHEN** a client requests model "vip-model" and the alias map maps it to "real-model-name"
- **THEN** the upstream request uses "real-model-name" as the model field

#### Scenario: Unknown alias
- **WHEN** a client requests a model name that is not in the alias map and no default is configured
- **THEN** the system returns HTTP 400 with a JSON error body and does not contact upstream

#### Scenario: Upstream model name rewritten back in response
- **WHEN** an upstream response carries the real model name in its body or streaming chunks
- **THEN** the system rewrites the model field back to the alias the client used

### Requirement: Streaming proxy passthrough
The system SHALL forward `stream: true` requests to upstream and relay the SSE response to the client byte-for-byte, preserving the `Content-Type: text/event-stream` header, modifying only the `model` field within each data chunk when alias rewriting applies.

#### Scenario: Streaming response relayed
- **WHEN** upstream returns a 200 with a text/event-stream body
- **THEN** the client receives the stream unmodified apart from any model-field rewrite, ending with the upstream `[DONE]` marker

#### Scenario: Malformed SSE chunk
- **WHEN** a streaming chunk cannot be parsed as JSON
- **THEN** the chunk is forwarded unchanged so the upstream stream is never corrupted by the proxy

### Requirement: Non-streaming proxy
The system SHALL forward non-streaming chat-completions requests and return the upstream JSON response body, status code, and selected headers (including `x-request-id` and rate-limit headers) to the client.

#### Scenario: Non-streaming chat completion
- **WHEN** a client sends a non-streaming chat-completions request
- **THEN** the client receives the upstream JSON body and status code, with the model field rewritten to the alias if applicable

### Requirement: 503 when pool exhausted
The system SHALL return HTTP 503 with a JSON error when no key can serve a request because all keys are on cooldown or retired.

#### Scenario: All keys unavailable
- **WHEN** every key is on cooldown or retired and a chat request arrives
- **THEN** the system returns HTTP 503 without contacting upstream

### Requirement: Surface last upstream error when pool exhausted

The gateway MUST return the last captured upstream error response (status and body) when the pool has no healthy key and the request previously received an upstream 429, 401, 402, or 403.

#### Scenario: Cooldowned key hides upstream 429

- **GIVEN** a single pool key that returns 429 from upstream
- **WHEN** a second request selects no available key
- **THEN** the gateway returns the upstream 429 response with its original body
- **AND** does not return a synthetic 503 no healthy key available

#### Scenario: Truly empty pool still returns 503

- **GIVEN** a pool with no eligible keys and no prior upstream error in the request
- **WHEN** a request selects no available key
- **THEN** the gateway returns 503 no healthy key available

### Requirement: Oversized request body rejected before upstream
The system SHALL reject a chat-completions request whose body exceeds the active `body_limit_mb` with HTTP 413 and a JSON error body, without contacting upstream.

#### Scenario: Body exceeds active limit
- **WHEN** a client sends a chat-completions body larger than the active `body_limit_mb`
- **THEN** the system returns HTTP 413 `body too large` and the upstream receives no request

### Requirement: Startup client construction failure is structured
The system SHALL report an invalid upstream proxy URL or a failed HTTP client build as a structured startup error identifying the offending setting, without panicking.

#### Scenario: Invalid proxy URL at startup
- **WHEN** `[upstream.proxy].url` is not a parseable proxy URL
- **THEN** client construction returns an error naming the proxy URL setting, and no panic occurs

### Requirement: Streaming heartbeat
The system SHALL inject an SSE comment line (`: ping`) into a streaming response whenever the upstream has been silent for longer than `[upstream].stream_heartbeat_secs`, and SHALL NOT inject heartbeat data events.

#### Scenario: Slow upstream kept alive
- **WHEN** a streaming upstream sends no chunk for longer than the configured heartbeat interval
- **THEN** the client receives `: ping` comment lines keeping the connection alive, followed by the upstream chunks unmodified (apart from model rewrite)

#### Scenario: Normal completion unaffected
- **WHEN** a streaming upstream completes normally with `[DONE]`
- **THEN** no event is emitted after `[DONE]` and the stream ends as before

### Requirement: Per-alias client allowlist
The system SHALL, when an alias profile sets `allowed_client_names`, reject chat requests from identities not in the list with 403 `model_not_allowed` before any upstream contact, in addition to the existing per-client model allowlist (both must pass).

#### Scenario: Unlisted client rejected
- **WHEN** a client whose identity is not in the alias's allowlist posts to that alias
- **THEN** the system returns 403 and upstream receives nothing

### Requirement: Per-alias behavior switches and parameter bounds
The system SHALL reject chat requests violating the alias profile's switches with 400 before upstream contact: `stream: true` when `allow_streaming = false` (`streaming_disabled`), a non-empty `tools` array when `allow_tools = false` (`tools_disabled`), and sampling values above configured maximums (`parameter_out_of_range`). When the client omits a sampling parameter that has a configured default, the system SHALL set the default on the upstream body.

#### Scenario: Streaming disabled for alias
- **WHEN** a client posts `stream: true` to an alias with `allow_streaming = false`
- **THEN** the system returns 400 `streaming_disabled` and upstream receives nothing

#### Scenario: Parameter above maximum
- **WHEN** a client sends `temperature` above the alias maximum
- **THEN** the system returns 400 `parameter_out_of_range` and upstream receives nothing

#### Scenario: Default applied when omitted
- **WHEN** a client omits `temperature` and the alias profile configures a default
- **THEN** the upstream body carries the configured default

### Requirement: Effective context limit and auto-compact
The effective context limit for a deployment SHALL be the minimum of the context knobs set anywhere in its resolution chain (`max_context_tokens`, deployment/alias/model `context_window_tokens`). For chat completions, when the alias enables `auto_compact` and the estimated size exceeds the limit, the system SHALL first compact deterministically — keeping contiguous system/developer messages, the first non-system message, and the most recent `keep_recent_turns` blocks (an assistant message carrying `tool_calls` plus its following tool results is one indivisible block) — and only reject with 413 `context_too_large` if the compacted body still exceeds the limit.

#### Scenario: Compaction avoids rejection
- **WHEN** a long chat history exceeds the limit and auto-compact is enabled for the alias
- **THEN** upstream receives the compacted body (system, first user turn, and recent turns preserved; middle turns dropped)

#### Scenario: Still too large after compaction
- **WHEN** the body still exceeds the limit after compaction (or compaction is disabled)
- **THEN** the system returns 413 `context_too_large` before upstream contact, as before

### Requirement: Per-client semantic response cache
The system SHALL, for chat requests whose alias enables the semantic cache with an embedding model configured, embed the conversation text via an OpenAI-compatible deployment (`POST {base_url}/v1/embeddings`) and look it up in a partition keyed by (client identity, alias): on a cosine-similarity hit at or above the alias threshold, the stored response SHALL be replayed without any chat upstream call (usage recorded with key name `semantic-cache`, headers `x-cache: HIT` and `x-semantic-cache: HIT`). Entries SHALL expire by the alias TTL. Streaming requests, requests with tools, and non-text content SHALL bypass the cache entirely. An embedding failure SHALL fall through to the normal path and never fail the client request. Answers SHALL never be served across different client identities.

#### Scenario: Paraphrase hits the cache
- **WHEN** a client asks a semantically identical question to one it asked before on the same alias (above threshold)
- **THEN** the stored answer is replayed and the chat upstream is not called again for that request

#### Scenario: Another client does not see the entry
- **WHEN** a different client identity asks the same question on the same alias
- **THEN** it is a miss and the chat upstream is called normally

#### Scenario: Embedding failure falls through
- **WHEN** the embeddings upstream errors
- **THEN** the chat request proceeds normally and can still succeed

#### Scenario: Streaming bypasses the cache
- **WHEN** a client posts `stream: true` to a semantic-cache alias
- **THEN** no embedding is requested and the stream is relayed live

### Requirement: Realtime WebSocket proxy
The system SHALL expose `GET /v1/realtime?model=<alias>` as a WebSocket upgrade endpoint guarded by the same gateway authentication, model allowlist, and IP allowlist as HTTP paths. It SHALL serve only OpenAI-compatible deployments: the first eligible deployment (in the alias's strategy order) is chosen once, one pool key from it authenticates the whole session (sticky), and text/binary frames are forwarded verbatim in both directions to `{base_url}/v1/realtime?model=<upstream_model>`. Usage from `response.done` events carrying `response.usage` SHALL be recorded once per such event.

#### Scenario: Session proxied end to end
- **WHEN** an authenticated client upgrades with a known alias
- **THEN** frames flow in both directions between client and upstream for the life of the session

#### Scenario: Unauthenticated upgrade rejected
- **WHEN** the Authorization header is missing or invalid
- **THEN** the system returns 401 and no WebSocket upgrade occurs

#### Scenario: No OpenAI-compatible deployment
- **WHEN** the alias resolves only to non-OpenAI-compatible deployments
- **THEN** the system returns 400 `realtime_not_supported` before any upgrade

### Requirement: Persistent admin-created shares
The system SHALL let master/admin identities create shares (`POST /_admin/v1/shares`) capturing an immutable, secret-free snapshot of the listed aliases' resolution (upstream model, base_url, deployments without keys, strategy, context limits), persisted to disk so shares survive restarts. Only master/admin may create or revoke. Reading a share at `GET /share/{id}` SHALL NOT require authentication: anyone who knows the id can read the (secret-free) snapshot; revoked, expired, malformed, or unknown shares SHALL answer 404.

#### Scenario: Share survives restart
- **WHEN** a share is created and the gateway restarts
- **THEN** `GET /share/{id}` still serves the same snapshot

#### Scenario: Non-admin cannot create
- **WHEN** a member/viewer identity posts to the shares endpoint
- **THEN** the system returns 403 and no share is written

#### Scenario: Snapshot contains no secrets
- **WHEN** a share created from a config with pool keys is read back
- **THEN** neither JSON nor HTML contains any API key, token, or system prompt value

#### Scenario: Revoke removes the share
- **WHEN** an admin deletes a share and it is read afterwards
- **THEN** the system returns 404

#### Scenario: Public read without login
- **WHEN** an unauthenticated client requests a valid share
- **THEN** the system serves the snapshot (HTML, or JSON with `?format=json`)

### Requirement: Web console at root
The system SHALL serve an HTML console page at `GET /` (embedded in the binary) that renders live pool state from the existing `/metrics` exposition and liveness from `/healthz`, refreshing periodically and indicating unreachability honestly when fetches fail. Console pages SHALL require a valid console session (see Console login requirement); unauthenticated browser requests SHALL be redirected to `/login`.

#### Scenario: Console loads with live data
- **WHEN** an operator opens `/` on a running gateway that has healthy pool keys
- **THEN** the page shows the gateway-ok strip, one row per pool key with its state, and per-alias request counts from the metrics exposition

#### Scenario: Gateway unreachable is stated
- **WHEN** the metrics/health fetches fail
- **THEN** the status strip reads unreachable instead of showing stale numbers as if live

#### Scenario: Unauthenticated console visit redirects to login
- **WHEN** a browser without a valid session cookie requests `/` (or another console page)
- **THEN** the system answers 302 to `/login` carrying the original path as `next`

### Requirement: Console sub-pages
The system SHALL serve static console pages at `/pool`, `/model`, `/log`, `/settings`, `/providers`, `/deployments`, `/profiles`, `/semantic`, `/realtime`, and `/share`, each embedded in the binary and rendering live data from the existing `/metrics`, `/healthz`, `/v1/models`, and `/_admin/v1/*` endpoints. Admin write actions from the browser SHALL use a token the operator types in the page (memory of the tab only, never persisted by the gateway).

#### Scenario: Pool page lists client keys
- **WHEN** an operator with an admin token opens `/pool`
- **THEN** client keys are listed from the Admin API without any token or hash values, and create/delete act through the same endpoints

#### Scenario: Pages never invent data
- **WHEN** an upstream endpoint a page depends on is unreachable
- **THEN** the page states that plainly instead of showing placeholder numbers as if live

### Requirement: Console login session
The system SHALL accept `POST /login` with a gateway token (master key or a valid, unexpired client key) and establish a server-side session returned as an HttpOnly `gw_session` cookie (24h expiry, SameSite=Lax). Failed logins SHALL answer 401 with a generic message. `POST /logout` SHALL destroy the session server-side. The session cookie SHALL NOT be accepted as an API credential anywhere else.

#### Scenario: Valid token logs in
- **WHEN** a client posts the master token to `/login`
- **THEN** it receives a session cookie and subsequent console pages load

#### Scenario: Invalid token rejected generically
- **WHEN** a client posts a wrong or expired token
- **THEN** the system answers 401 without revealing which check failed

### Requirement: Multi-model alias serving
The system SHALL serve an alias whose resolved deployments span different model profiles and provider dialects through the existing per-deployment attempt machinery: each deployment is translated by its own adapter, fallback crosses deployments regardless of dialect, and every client-visible response (including streamed chunks) carries the public alias as `model` in OpenAI shape.

#### Scenario: Fallback crosses dialects
- **WHEN** an alias lists an OpenAI deployment first and an Anthropic deployment second, and the OpenAI deployment exhausts its attempts with failures
- **THEN** the request is served by the Anthropic deployment and the client receives an OpenAI-shaped completion naming the alias

#### Scenario: Alias name in responses
- **WHEN** any deployment of a multi-model alias serves a response
- **THEN** the response `model` field is the client-facing alias, never an upstream model name

### Requirement: Stream TTFT timeout
The system SHALL, when `[upstream].stream_ttft_timeout_secs` is set above 0, end a streaming relay with the structured terminal error event (and no `[DONE]`, no usage record) if no upstream byte arrives within that many seconds of the relay starting.

#### Scenario: No first byte within TTFT budget
- **WHEN** `stream_ttft_timeout_secs` is set and the upstream sends nothing within the budget
- **THEN** the client receives one terminal error data event, the stream ends without `[DONE]`, and no usage is recorded

### Requirement: Stream idle timeout
The system SHALL, when `[upstream].stream_idle_timeout_secs` is set above 0, end a streaming relay with the structured terminal error event (and no `[DONE]`, no usage record) if the gap between successive upstream bytes exceeds that many seconds. Heartbeat `: ping` comments continue to be injected below the active timeout threshold.

#### Scenario: Silent gap exceeds idle budget
- **WHEN** `stream_idle_timeout_secs` is set and the upstream goes silent longer than the budget after at least one byte
- **THEN** already-relayed chunks reach the client, followed by exactly one terminal error data event, and the stream ends without `[DONE]`

#### Scenario: Timeouts disabled by default
- **WHEN** both timeouts are 0 (the default)
- **THEN** streaming behavior is unchanged from before this requirement (heartbeat only)

### Requirement: Anti-buffering header on streaming responses
The system SHALL set `X-Accel-Buffering: no` on streaming (SSE) responses.

#### Scenario: Streaming response header
- **WHEN** a client requests `stream: true` and upstream returns 200
- **THEN** the response carries `X-Accel-Buffering: no` and `Content-Type: text/event-stream`

### Requirement: Structured mid-stream error event
The system SHALL, when the upstream stream fails mid-relay, emit a final SSE data event carrying a JSON error object (`{"error": {"message": ..., "type": "upstream_error"}}`) and then end the stream, without emitting `[DONE]`.

#### Scenario: Upstream stream interrupted
- **WHEN** upstream sends at least one chunk and then the stream errors
- **THEN** the client receives the valid chunks, then exactly one terminal error data event, and the stream ends without `[DONE]`

### Requirement: Disconnect cancels upstream work
The system SHALL stop pulling from the upstream stream when the client disconnects, so the upstream request is cancelled promptly rather than running to completion unattended.

#### Scenario: Client disconnects mid-stream
- **WHEN** a client disconnects while a streaming response is in progress
- **THEN** the upstream streaming work is cancelled shortly after the disconnect instead of continuing to consume the upstream response

### Requirement: Streaming usage requested by default
The system SHALL set `stream_options.include_usage` to `true` on the upstream body of a streaming request when the client has not set that field, and SHALL NOT overwrite an explicit client value.

#### Scenario: Client did not set include_usage
- **WHEN** a streaming request arrives without `stream_options.include_usage`
- **THEN** the upstream body carries `stream_options.include_usage: true`

#### Scenario: Client set include_usage false
- **WHEN** a streaming request arrives with `stream_options.include_usage: false`
- **THEN** the upstream body still carries `false`

#### Scenario: Non-streaming request untouched
- **WHEN** a non-streaming request arrives
- **THEN** no `stream_options` field is added by the gateway

### Requirement: Usage recorded for completed requests
The system SHALL record one structured tracing event per completed request carrying the client alias, upstream model name, pool key name, stream flag, status, and token counts (`prompt_tokens`, `completion_tokens`, `total_tokens`) when the upstream response provides them, and SHALL NOT include request/response bodies or secret values in that record.

#### Scenario: Non-streaming usage recorded and passed through
- **WHEN** upstream returns a JSON completion containing `usage`
- **THEN** the client receives the response with `usage` intact (model rewritten to the alias as before) and one structured usage record is emitted

#### Scenario: Streaming final usage recorded
- **WHEN** a streaming response ends normally and its final data chunk carries `usage`
- **THEN** one structured usage record is emitted with those token counts, and the client still receives every chunk unmodified apart from the model rewrite

#### Scenario: No usage available
- **WHEN** a completed response carries no `usage` object
- **THEN** the request completes normally for the client and no usage counts are recorded for it

### Requirement: Request ID propagation
The system SHALL derive a request ID for every request: the client's `X-Request-Id` header value when it is 1–128 bytes of ASCII printable non-space characters, otherwise a generated `req_<32 lowercase hex>` value. The same ID SHALL be sent to upstream as `X-Request-Id`, returned to the client as `X-Request-Id` (unless the forwarded upstream response already carries its own), and recorded as the `request_id` field of the request's tracing span and usage records.

#### Scenario: No client header
- **WHEN** a request arrives without `X-Request-Id`
- **THEN** the gateway generates an ID, the upstream receives that ID in `X-Request-Id`, and the client response carries the same ID

#### Scenario: Valid client header honored
- **WHEN** a request arrives with `X-Request-Id: client-abc`
- **THEN** upstream and the client response both carry `client-abc`

#### Scenario: Invalid client header replaced
- **WHEN** a request arrives with an `X-Request-Id` that is empty, longer than 128 bytes, or contains spaces/non-ASCII
- **THEN** the gateway uses a generated ID instead, and the invalid value is never forwarded upstream

#### Scenario: Upstream response ID preserved
- **WHEN** an upstream error response being passed through carries its own `x-request-id`
- **THEN** the client receives the upstream value (existing passthrough behavior), while gateway logs still record the gateway request ID

### Requirement: Graceful drain on shutdown signal
The system SHALL, upon a termination signal (SIGINT, and SIGTERM where supported), stop accepting new connections and allow in-flight requests and streams to complete before the process exits.

#### Scenario: Active stream finishes during drain
- **WHEN** shutdown is triggered while a streaming response is in progress
- **THEN** the in-flight stream continues to its normal completion (including `[DONE]`) and only then does serving end

#### Scenario: No new connections after drain begins
- **WHEN** shutdown has been triggered
- **THEN** new connection attempts are refused instead of being served

### Requirement: Gateway-generated error envelope
The system SHALL shape every error it generates itself as `{"error": {"message": ..., "type": ..., "code": ..., "param": ...}}` with `param` present as `null` when no specific field is at fault, and SHALL leave upstream error bodies passed through unchanged.

#### Scenario: Authentication failure
- **WHEN** a client presents no or a wrong gateway key
- **THEN** the response is 401 with `error.code` = `invalid_api_key` and `error.param` = null, and upstream is not contacted

#### Scenario: Unknown model alias names its parameter
- **WHEN** a client requests an unconfigured model alias
- **THEN** the response is 400 with `error.code` = `unknown_model_alias` and `error.param` = `"model"`

#### Scenario: Missing messages names its parameter
- **WHEN** a chat request body has no `messages` array
- **THEN** the response is 400 with `error.param` = `"messages"`

#### Scenario: Rate limit fallback is coded
- **WHEN** all attempts are rate limited and no upstream error body is available to pass through
- **THEN** the synthetic 429 carries `error.code` = `rate_limit_exceeded`

#### Scenario: Upstream passthrough untouched
- **WHEN** an upstream error response is passed through to the client
- **THEN** its body is forwarded byte-for-byte as before this change

### Requirement: Embeddings endpoint
The system SHALL expose `POST /v1/embeddings` requiring the gateway key, SHALL resolve the client `model` through the alias map, SHALL require an `input` field (string or array), SHALL NOT apply prompt injection, and SHALL relay the upstream JSON response with the model field rewritten back to the client alias.

#### Scenario: Successful embedding request
- **WHEN** a client posts a valid embeddings body with a known alias
- **THEN** upstream receives the upstream model name and the client receives the embedding data with `model` rewritten to the alias

#### Scenario: Missing input rejected
- **WHEN** an embeddings body has no `input` field
- **THEN** the system returns 400 with `error.code` = `missing_input` and `error.param` = `"input"`, without contacting upstream

#### Scenario: Unauthenticated rejected
- **WHEN** an embeddings request has no valid gateway key
- **THEN** the system returns 401 `invalid_api_key` without contacting upstream

### Requirement: Legacy completions endpoint
The system SHALL expose `POST /v1/completions` requiring the gateway key, SHALL resolve the client `model` through the alias map, SHALL require a `prompt` field (non-empty string, non-empty array of strings, or non-empty array of token-id integers), SHALL support `stream: true` via the same SSE relay as chat completions, and SHALL NOT apply prompt injection.

#### Scenario: Non-streaming completion
- **WHEN** a client posts a valid legacy completion body with a known alias
- **THEN** upstream receives the upstream model name and the client receives the completion with `model` rewritten to the alias

#### Scenario: Streaming completion
- **WHEN** a client posts a streaming legacy completion
- **THEN** chunks are relayed with model rewrite and upstream is asked for final usage unless the client set `include_usage` explicitly

#### Scenario: Token-id array prompt accepted
- **WHEN** a client posts a legacy completion with `prompt` as an array of token-id integers
- **THEN** upstream receives the array verbatim and the completion proceeds normally

#### Scenario: Mixed-type prompt array rejected
- **WHEN** a client posts `prompt` as an array mixing strings and integers
- **THEN** the system returns 400 with `error.code` = `missing_prompt`, without contacting upstream

#### Scenario: Missing prompt rejected
- **WHEN** a completions body has no `prompt` field
- **THEN** the system returns 400 with `error.code` = `missing_prompt` and `error.param` = `"prompt"`, without contacting upstream

### Requirement: Responses endpoint
The system SHALL expose `POST /v1/responses` requiring the gateway key, SHALL resolve the client `model` through the alias map, SHALL require an `input` field to be present, SHALL support `stream: true` via the same SSE relay as chat completions, SHALL forward `instructions` verbatim, and SHALL NOT apply prompt injection.

#### Scenario: Non-streaming response
- **WHEN** a client posts a valid Responses body with a known alias
- **THEN** upstream receives the upstream model name and the client receives the response object with `model` rewritten to the alias

#### Scenario: Streaming response events
- **WHEN** a client posts a streaming Responses request
- **THEN** events are relayed with model rewrite on events that carry `model`, other events verbatim, ending with `[DONE]`

#### Scenario: Missing input rejected
- **WHEN** a Responses body has no `input` field
- **THEN** the system returns 400 with `error.code` = `missing_input` and `error.param` = `"input"`, without contacting upstream

#### Scenario: Instructions untouched
- **WHEN** a Responses body carries `instructions`
- **THEN** upstream receives them exactly as sent by the client

### Requirement: Moderations endpoint
The system SHALL expose `POST /v1/moderations` requiring the gateway key, SHALL require an `input` field (string or array of strings), SHALL resolve `model` through the alias map only when the client sends one, SHALL forward the request without a `model` field when the client sent none, and SHALL NOT apply prompt injection or streaming.

#### Scenario: Moderation without model
- **WHEN** a client posts a moderation body without `model`
- **THEN** upstream receives the body without a `model` field and the moderation result is returned to the client

#### Scenario: Moderation with alias model
- **WHEN** a client posts a moderation body with a known alias as `model`
- **THEN** upstream receives the upstream model name

#### Scenario: Missing input rejected
- **WHEN** a moderations body has no `input` field
- **THEN** the system returns 400 with `error.code` = `missing_input` and `error.param` = `"input"`, without contacting upstream

### Requirement: Per-deployment attempt budget
The system SHALL cap attempts within one deployment per client request at that deployment's `max_attempts` when set (minimum 1), otherwise at `1 + [upstream].max_retries`. Exhausting a deployment's budget SHALL move to the next deployment in the attempt order.

#### Scenario: Deployment attempt budget honored
- **WHEN** a deployment sets `max_attempts = 1` and its upstream keeps failing retryably
- **THEN** exactly one attempt is made against that deployment for the request before moving on

### Requirement: Context size guard
The system SHALL estimate request tokens as ceil(json_chars / 4) of the final upstream body and, when a deployment's `max_context_tokens` is set and exceeded, reject with HTTP 413 `context_too_large` before contacting that deployment's upstream.

#### Scenario: Oversized context for deployment rejected
- **WHEN** a request targets a deployment whose `max_context_tokens` is below the estimated size
- **THEN** the system returns 413 with `error.code` = `context_too_large` and upstream receives nothing

### Requirement: Client identity and model allowlist
The system SHALL authenticate each request as either the master gateway key or one client key (unexpired), carrying that identity into usage records. A client key with `allowed_models` SHALL be rejected with 403 `model_not_allowed` (param `"model"`) for aliases outside its list, and `GET /v1/models` SHALL list only permitted aliases for that identity. The master key SHALL retain full access.

#### Scenario: Client key within allowlist
- **WHEN** a client key requests an alias in its allowed_models
- **THEN** the request proceeds normally and usage records carry its name

#### Scenario: Client key outside allowlist
- **WHEN** a client key requests an alias not in its allowed_models
- **THEN** the system returns 403 with `error.code` = `model_not_allowed` and upstream is not contacted

#### Scenario: Expired client key rejected
- **WHEN** a client key's `expires_at` is in the past
- **THEN** authentication fails with 401 `invalid_api_key`

#### Scenario: Models list filtered
- **WHEN** a client key with allowlist calls `GET /v1/models`
- **THEN** only its permitted configured aliases are listed

### Requirement: Per-client rate limiting enforcement
The system SHALL enforce the authenticated identity's configured RPM (token bucket per minute), TPM (deducted from actual recorded usage), and concurrent-attempt limits before contacting upstream. Violations SHALL return HTTP 429 with `error.code` = `rate_limit_exceeded`, a `Retry-After` header, and SHALL NOT contact upstream. Responses for limited identities SHALL carry `x-ratelimit-limit-*` and `x-ratelimit-remaining-*` headers.

#### Scenario: RPM limit trips
- **WHEN** an identity exceeds its requests-per-minute budget
- **THEN** further requests receive 429 with rate-limit headers until the bucket refills

#### Scenario: Concurrent limit trips
- **WHEN** an identity already has its maximum concurrent attempts in flight
- **THEN** the next request receives 429 instead of starting another attempt

#### Scenario: Unlimited identity unaffected
- **WHEN** an identity has no configured limits
- **THEN** requests proceed exactly as before this change

### Requirement: Usage store recording
The system SHALL record each completed request's token usage and computed cost into an aggregated usage store keyed by (client identity, alias, upstream model), retaining the most recent events in a bounded ring.

#### Scenario: Cost aggregated per identity and model
- **WHEN** a priced model completes a request with usage
- **THEN** the store aggregates its tokens and micro-USD cost under that identity and model

### Requirement: Budget enforcement
The system SHALL reject a request with HTTP 429 `budget_exceeded` before contacting upstream when the authenticated identity's accumulated cost has reached its configured `budget_usd_micro`, including `x-budget-limit-micro-usd` and `x-budget-remaining-micro-usd` headers.

#### Scenario: Budget exhausted
- **WHEN** an identity's accumulated cost meets or exceeds its budget
- **THEN** further requests receive 429 `budget_exceeded` and upstream receives nothing

### Requirement: Prometheus metrics endpoint
The system SHALL expose `GET /metrics` returning Prometheus text format with usage counters/cost from the usage store and pool state gauges, without requiring authentication (local scraper trust model, same as `/healthz`).

#### Scenario: Metrics after traffic
- **WHEN** a request has completed successfully
- **THEN** `/metrics` contains the corresponding `gatewhy_requests_total` series with value at least 1

### Requirement: Readiness endpoint
The system SHALL expose `GET /ready` returning HTTP 200 only when at least one configured deployment has an available key, and HTTP 503 otherwise. `/ready` SHALL differ semantically from `/healthz` (liveness): readiness means able to serve now.

#### Scenario: Ready when a key is available
- **WHEN** at least one deployment has an available key
- **THEN** `/ready` returns 200

#### Scenario: Not ready when all keys restricted
- **WHEN** every configured deployment's keys are on cooldown or retired (or no alias is configured)
- **THEN** `/ready` returns 503 while `/healthz` still returns 200

### Requirement: Admin API master-only protection
The system SHALL expose `/_admin/v1/*` endpoints requiring the master gateway key: unauthenticated requests SHALL receive 401, and authenticated non-master identities SHALL receive 403.

#### Scenario: Client key forbidden from admin
- **WHEN** a client key calls any `/_admin/v1/*` endpoint
- **THEN** the system returns 403 and no state changes

### Requirement: Client key administration
The system SHALL create client keys via `POST /_admin/v1/client-keys` returning the token exactly once (`token_once`) while storing only its SHA-256 hash, list keys without secrets, and revoke keys via `DELETE /_admin/v1/client-keys/{name}` after which the token no longer authenticates. All mutations SHALL go through the validated config swap, so a rejected mutation leaves the previous configuration fully active.

#### Scenario: Create then use then revoke
- **WHEN** an operator creates a client key, uses its token once, then deletes it
- **THEN** the token works between creation and deletion and returns 401 afterwards

#### Scenario: Duplicate name rejected
- **WHEN** creating a client key whose name already exists
- **THEN** the system responds 409 and the existing key is unchanged

### Requirement: Admin audit log
The system SHALL record each admin mutation attempt by the master identity (action, target, timestamp, request_id when present) into a bounded in-memory audit ring readable via `GET /_admin/v1/audit`.

#### Scenario: Mutation audited
- **WHEN** a client key is created through the Admin API
- **THEN** the audit log contains an entry naming the action and target

### Requirement: Exact-match response cache
When caching is enabled, the system SHALL key entries by a hash of (path, deployment id, final upstream body), store only successful non-streaming responses for the configured TTL, and serve repeats from cache with `x-cache: HIT` without contacting upstream. Hits SHALL still be recorded in the usage store. Error responses and streaming responses SHALL never be cached.

#### Scenario: Identical repeat served from cache
- **WHEN** the same non-streaming request is sent twice with caching enabled
- **THEN** upstream receives one call, the second response carries `x-cache: HIT` and is identical

#### Scenario: Different request misses
- **WHEN** a request differs from any cached entry
- **THEN** upstream is called and the response carries `x-cache: MISS`

#### Scenario: Errors never cached
- **WHEN** upstream returns an error status
- **THEN** nothing is stored for that key and a repeat request reaches upstream again

### Requirement: IP allowlist enforcement
The system SHALL enforce a client identity's `allowed_ips` (when set) against the TCP connection's source address — never forwarded headers — returning 403 `ip_not_allowed` without contacting upstream on mismatch, and failing closed when the source address is unavailable.

#### Scenario: Disallowed source rejected
- **WHEN** a client key with `allowed_ips` is used from an address outside the list
- **THEN** the system returns 403 with `error.code` = `ip_not_allowed` and upstream receives nothing

#### Scenario: Allowed source passes
- **WHEN** the source address matches an allowlist entry
- **THEN** the request proceeds normally after authentication

### Requirement: Security response headers
The system SHALL set `x-content-type-options: nosniff`, `cache-control: no-store`, and `referrer-policy: no-referrer` on gateway-produced responses (including its errors), without overwriting values already set by the upstream passthrough path.

#### Scenario: Headers present on success and error
- **WHEN** any gateway-handled request completes (success relay or gateway error)
- **THEN** the three security headers are present on the response

### Requirement: Generic webhook usage exporter
When `[telemetry].webhook_url` is configured, the system SHALL enqueue one JSON event per completed usage record (names and numbers only — never bodies or secrets) to a bounded background queue and POST them to the configured URL with the configured timeout. Enqueueing SHALL never block or fail the request path; when the queue is full, events SHALL be dropped and counted.

#### Scenario: Event delivered to webhook
- **WHEN** a request completes with usage recorded and a webhook URL is configured
- **THEN** the webhook endpoint receives one JSON POST describing that completion

#### Scenario: Exporter disabled by default
- **WHEN** no webhook URL is configured
- **THEN** no network traffic is generated and request behavior is unchanged

### Requirement: Admin API role enforcement
The system SHALL gate `/_admin/v1/*` by identity role: mutations (POST/DELETE/PATCH) require master or `admin`; general reads require master, `admin`, or `member`; usage and pricing reads additionally allow `viewer`. Unauthenticated requests SHALL receive 401 and insufficient-role requests 403, with no state changes.

#### Scenario: Admin role mutates
- **WHEN** a client key with role `admin` creates another client key
- **THEN** the creation succeeds as it would for the master key

#### Scenario: Member cannot mutate
- **WHEN** a client key with role `member` attempts a mutation endpoint
- **THEN** the system returns 403 and nothing changes

#### Scenario: Viewer is read-limited
- **WHEN** a client key with role `viewer` lists client keys or mutates
- **THEN** the system returns 403, while usage reads remain available

### Requirement: Anthropic deployment translation
The system SHALL, for deployments with `provider = "anthropic"`, translate OpenAI chat requests into Anthropic Messages requests and translate non-streaming Messages responses back into OpenAI-shaped completions. For streaming requests it SHALL translate Messages events into OpenAI chunks. Unknown content parts (non-text) in translated non-streaming requests SHALL be rejected with 400 `unsupported_content` rather than silently dropped.

#### Scenario: Chat completion via Anthropic deployment
- **WHEN** a client posts a chat completion whose alias resolves to an anthropic deployment
- **THEN** upstream receives a Messages-formatted request and the client receives an OpenAI-shaped completion with the alias restored

#### Scenario: Streaming completion via Anthropic deployment
- **WHEN** a client posts `stream: true` resolving to an anthropic deployment
- **THEN** the client receives OpenAI-shaped chunks (model rewritten to the alias) ending with `[DONE]`, and usage from the terminal Messages event is recorded

### Requirement: Azure deployment addressing
The system SHALL, for deployments with `provider = "azure"`, address upstream at `{base_url}/openai/deployments/{deployment}/{path}?api-version={version}`, authenticating with the `api-key` header and no Bearer token. The request and response bodies SHALL pass through verbatim (OpenAI dialect), and streaming SHALL be supported via the existing SSE relay. `deployment` defaults to the deployment's `upstream_model` and `version` defaults to a stated constant, both overridable in config.

#### Scenario: Chat completion via Azure deployment
- **WHEN** a client posts a chat completion whose alias resolves to an azure deployment
- **THEN** upstream receives the OpenAI-shaped body at the deployment-scoped URL with `api-key` auth and the configured `api-version`

#### Scenario: Streaming via Azure deployment
- **WHEN** a client posts `stream: true` resolving to an azure deployment
- **THEN** the client receives the SSE stream with `model` rewritten to the alias and usage recorded as for OpenAI deployments

### Requirement: Gemini deployment translation
The system SHALL, for deployments with `provider = "gemini"`, translate OpenAI chat requests into Gemini `generateContent` requests (system messages into `systemInstruction`, sampling fields into `generationConfig`) and translate responses back into OpenAI-shaped completions, authenticating with the `x-goog-api-key` header. Unknown content parts (non-text) SHALL be rejected with 400 `unsupported_content` rather than silently dropped. For streaming requests it SHALL translate `streamGenerateContent` events into OpenAI chunks.

#### Scenario: Chat completion via Gemini deployment
- **WHEN** a client posts a chat completion whose alias resolves to a gemini deployment
- **THEN** upstream receives a `generateContent` request at the model-scoped URL with `x-goog-api-key` auth and the client receives an OpenAI-shaped completion with the alias restored

#### Scenario: Streaming completion via Gemini deployment
- **WHEN** a client posts `stream: true` resolving to a gemini deployment
- **THEN** the client receives OpenAI-shaped chunks (model rewritten to the alias) ending with `[DONE]`, and usage from the terminal event is recorded when present

### Requirement: Bedrock deployment translation
The system SHALL, for deployments with `provider = "bedrock"`, translate OpenAI chat requests into Bedrock Converse requests (system messages into `system`, sampling fields into `inferenceConfig`) and translate responses back into OpenAI-shaped completions. Requests SHALL be signed with AWS SigV4 using the pool key in `accessKeyId:secretAccessKey` form and the deployment's configured `region` (required by validation); a malformed pool key SHALL be rejected with 503 `upstream_key_malformed` before upstream contact. Unknown content parts (non-text) SHALL be rejected with 400 `unsupported_content` rather than silently dropped. For streaming requests it SHALL decode the AWS binary event-stream framing and translate Converse events into OpenAI chunks; a mid-stream Bedrock exception SHALL surface as one structured terminal error chunk and end the stream without `[DONE]`.

#### Scenario: Chat completion via Bedrock deployment
- **WHEN** a client posts a chat completion whose alias resolves to a bedrock deployment
- **THEN** upstream receives a Converse request at the model-scoped URL with a valid SigV4 `Authorization` header and the client receives an OpenAI-shaped completion with the alias restored

#### Scenario: Streaming completion via Bedrock deployment
- **WHEN** a client posts `stream: true` resolving to a bedrock deployment
- **THEN** the client receives OpenAI-shaped chunks (model rewritten to the alias) ending with `[DONE]`, and usage from the terminal Converse event is recorded when present

#### Scenario: Mid-stream Bedrock exception
- **WHEN** the upstream Bedrock stream emits an exception event
- **THEN** the client receives one structured terminal error chunk, the stream ends without `[DONE]`, and no usage is recorded for the partial stream

#### Scenario: Malformed Bedrock pool key
- **WHEN** a bedrock deployment's pool key is not in `accessKeyId:secretAccessKey` form
- **THEN** the system returns 503 `upstream_key_malformed` and upstream receives nothing

### Requirement: Native Messages endpoint
The system SHALL expose `POST /v1/messages` requiring the gateway key, resolving `model` as a gateway alias to a deployment, and forwarding the body to that deployment in its native dialect. A model that does not resolve SHALL return 400 `unknown_model_alias`.

#### Scenario: Native messages forwarded
- **WHEN** a client posts to `/v1/messages` with an alias resolving to an anthropic deployment
- **THEN** upstream receives the Messages-shaped body with Anthropic auth headers

### Requirement: Models list requires gateway key

The GET /v1/models endpoint MUST require the same Authorization Bearer gateway-key header as /v1/chat/completions.

#### Scenario: Unauthenticated models request rejected

- **GIVEN** a gateway without a valid Authorization header
- **WHEN** a GET /v1/models request is made
- **THEN** the gateway returns 401 invalid gateway key

#### Scenario: Authenticated models request succeeds

- **GIVEN** a gateway with a valid Authorization Bearer gateway-key header
- **WHEN** a GET /v1/models request is made
- **THEN** the gateway returns 200 with the configured alias list
