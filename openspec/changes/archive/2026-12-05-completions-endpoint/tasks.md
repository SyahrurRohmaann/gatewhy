# Tasks — POST /v1/completions (Legacy)

## 1. Endpoint

- [x] 1.1 `lib.rs`: route `/v1/completions` (GET+POST)
- [x] 1.2 `proxy.rs`: handler completions — auth, body limit, parse, validasi `prompt`, resolve alias, include_usage untuk stream, **tanpa** injeksi; path upstream `completions`; `route()` dispatch

## 2. Test

- [x] 2.1 E2E non-streaming: model ter-rewrite ke/dari alias, teks pilihan diteruskan
- [x] 2.2 E2E streaming: chunk + [DONE] ter-relay, model ter-rewrite, upstream mengamati include_usage true
- [x] 2.3 E2E validasi: tanpa `prompt` → 400 `missing_prompt`, param `"prompt"`, upstream tidak tersentuh
- [x] 2.4 E2E auth: tanpa gateway key → 401 `invalid_api_key`

## 3. Verifikasi

- [x] 3.1 `cargo test` penuh hijau (53 unit + 37 e2e)
- [x] 3.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 3.3 `cargo fmt --check` bersih
- [x] 3.4 `cargo build --release` berhasil
- [x] 3.5 Update docs (04-api-contract, 11-roadmap)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change.
