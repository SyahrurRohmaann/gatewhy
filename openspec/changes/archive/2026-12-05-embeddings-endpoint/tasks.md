# Tasks — POST /v1/embeddings

## 1. Refactor bersama

- [x] 1.1 `proxy.rs`: ekstrak loop attempt dari `chat_completions` menjadi `run_attempts(...)`; `ForwardCtx` mendapat `path: &'static str`; `forward` memakai path dari ctx — verifikasi seluruh test lama tetap hijau tanpa diubah

## 2. Endpoint

- [x] 2.1 `lib.rs`: route `/v1/embeddings` (GET+POST seperti chat)
- [x] 2.2 `proxy.rs`: handler passthrough embeddings — auth, body limit, parse, validasi `input` (400 `missing_input`), resolve alias, **tanpa** injeksi; path upstream `embeddings`

## 3. Test

- [x] 3.1 E2E sukses: fake upstream embeddings menerima model ter-rewrite; respons `data[0].embedding` mencapai klien; `model` di respons ditulis balik ke alias
- [x] 3.2 E2E validasi: tanpa `input` → 400 `missing_input`, param `"input"`, upstream tidak tersentuh
- [x] 3.3 E2E auth: tanpa gateway key → 401 `invalid_api_key` (`embeddings_requires_auth`)

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (53 unit + 33 e2e)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (04-api-contract endpoint, 11-roadmap Tahap 2)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change.
