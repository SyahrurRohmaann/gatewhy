# Tasks — POST /v1/responses

## 1. Endpoint

- [x] 1.1 `lib.rs`: route `/v1/responses` (GET+POST)
- [x] 1.2 `proxy.rs`: handler responses — auth, body limit, parse, validasi keberadaan `input`, resolve alias, include_usage untuk stream, **tanpa** injeksi; path upstream `responses`; dispatch di `route()`; rewrite SSE juga `response.model`
- [x] 1.3 `prompt.rs`: `extract_usage` membaca fallback `response.usage` (+ nama input/output) — verifikasi unit test (task)

## 2. Test

- [x] 2.1 E2E non-streaming: model ter-rewrite, `instructions` diteruskan verbatim, output object utuh
- [x] 2.2 E2E streaming: event delta ter-relay dengan rewrite model di event yang membawanya (termasuk `response.model`), [DONE] di akhir
- [x] 2.3 E2E validasi: tanpa `input` → 400 `missing_input`; tanpa auth → 401
- [x] 2.4 Unit `prompt`: ekstraksi dari `response.usage` nested

## 3. Verifikasi

- [x] 3.1 `cargo test` penuh hijau (53 unit + 40 e2e)
- [x] 3.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 3.3 `cargo fmt --check` bersih
- [x] 3.4 `cargo build --release` berhasil
- [x] 3.5 Update docs (04-api-contract, 11-roadmap)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change.
