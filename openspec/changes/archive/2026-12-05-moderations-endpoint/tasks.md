# Tasks — POST /v1/moderations

## 1. Endpoint

- [x] 1.1 `lib.rs`: route `/v1/moderations` (GET+POST)
- [x] 1.2 `proxy.rs`: handler moderations — auth, body limit, parse, validasi `input`, resolve alias **hanya bila model ada**, tanpa injeksi/streaming; path upstream `moderations`; dispatch

## 2. Test

- [x] 2.1 E2E sukses tanpa model: upstream menerima body tanpa field model; hasil moderasi diteruskan
- [x] 2.2 E2E sukses dengan model alias: upstream menerima nama upstream
- [x] 2.3 E2E validasi: tanpa `input` → 400 `missing_input`
- [x] 2.4 E2E auth: tanpa gateway key → 401

## 3. Verifikasi

- [x] 3.1 `cargo test` penuh hijau (53 unit + 43 e2e)
- [x] 3.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 3.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 3.5 Update docs (04-api-contract, 11-roadmap — Tahap 2 ditandai selesai)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change.
