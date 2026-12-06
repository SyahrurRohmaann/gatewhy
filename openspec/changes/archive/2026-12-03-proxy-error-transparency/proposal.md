# Purpose

Follow-up to archived change `ai-gateway-rust`. Live verification against the Dahl upstream exposed three gaps in the shipped gateway:

1. An actionable upstream 429 (e.g. `model_concurrency`) was converted into a bare 503 `no healthy key available` when the 429 cooldowned the only pool key before the retry exhausted. The client lost the upstream's real error body and retry guidance.
2. No proxy support for the upstream hop, so IP/geo egress rate limits could not be routed around.
3. `GET /v1/models` did not require the gateway key, leaking the configured alias list to unauthenticated callers.

## Spec Delta

- `proxy-routing`: when the pool has no healthy key and the request already captured an upstream 4xx (429 rate-limit or 401/402/403 auth failure), return that upstream error (status + body) instead of a synthetic 503.
- `proxy-routing`: `GET /v1/models` requires the same `Authorization: Bearer <gateway-key>` as chat completions.
- `config`: optional `[upstream].proxy` (url + basic-auth username/password) wired into the upstream `reqwest::Client`.
