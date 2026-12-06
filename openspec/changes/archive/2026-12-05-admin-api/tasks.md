# Tasks — Admin API

## 1. Modul admin

- [x] 1.1 `admin.rs`: `AdminState` (audit ring 256), handler master-only (401/403), CRUD client-keys (list tanpa plaintext — fingerprint saja, POST dengan token_once, DELETE), pricing GET/PATCH, usage snapshot, audit list, openapi.json — unit test audit cap
- [x] 1.2 `lib.rs` + `state.rs`: route `/_admin/v1/*` (sintaks `{name}` axum 0.8), `SharedState.admin`

## 2. Mutasi lewat swap

- [x] 2.1 Semua mutasi: clone config aktif → ubah → resolve/validate → `swap`; gagal → error terstruktur tanpa perubahan; sukses → audit entry

## 3. Test

- [x] 3.1 Unit: audit ring capped 256 (dibuktikan)
- [x] 3.2 E2E: buat key (master, 201 + token_once) → token bekerja untuk chat; duplikat → 409; daftar tidak memuat token; client key ke admin → 403; tanpa auth → 401; DELETE → token sama kini 401; audit memuat create+delete

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (72 unit + 56 e2e + live-skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (04-api-contract admin section, 11-roadmap)

## Workflow follow-up

- Archive setelah hijau; cache (4.6) menyusul.
