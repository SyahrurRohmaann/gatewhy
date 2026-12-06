# Tasks — Virtual Key Per-Klien

## 1. Skema & modul auth

- [x] 1.1 `config.rs`: `[[auth.client_keys]]` (`ClientKeyEntry { name, key_hash?, key_env?, allowed_models?, expires_at?, resolved_hash }`) + validasi (nama unik/non-kosong, tepat satu kredensial, hash 64-hex, allowed_models non-kosong bila ada) + resolve env & pra-hash saat load
- [x] 1.2 `auth.rs`: `ClientIdentity`, `authenticate(config, authorization, now_unix)` (master + client keys, constant-time SHA-256, expiry) — unit test

## 2. Integrasi handler

- [x] 2.1 `proxy.rs`: identitas diautentikasi sekali di `route_request` dan dibawa `ChatProxy`; `require_auth`/`require_model_allowed` di semua handler; `models_list` ter-filter; `UsageLogCtx.client_name` dari `ForwardCtx.client_name`
- [x] 2.2 `lib.rs`: pub mod auth

## 3. Test

- [x] 3.1 Unit auth: master cocok; client key cocok; kedaluwarsa ditolak; salah ditolak; allowlist
- [x] 3.2 E2E: client key valid memakai model yang diizinkan; di luar allowlist → 403 tanpa menyentuh upstream; models list ter-filter untuk client key dan penuh untuk master; kedaluwarsa → 401

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (64 unit + 52 e2e + live-skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (06-config auth baru + cara membuat hash, 11-roadmap)

## Workflow follow-up

- Archive setelah hijau; rate limiting (4.2) memakai ClientIdentity ini.
