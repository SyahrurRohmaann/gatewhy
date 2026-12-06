# Tasks — Share persisten (7e)

## 1. Store + snapshot (share.rs)

- [x] 1.1 `share.rs`: `ShareSnapshot`/`ShareAlias` (serde), `ShareStore` (put atomik tmp+rename, get dengan validasi id + expiry, list, revoke), escape HTML, render halaman; unit test: round-trip file, id traversal ditolak, kedaluwarsa, korup → None

## 2. Config + wiring

- [x] 2.1 `config.rs`: `[share].data_dir` (default `./shares`); `AppConfig.share_store`; `.gitignore` tambah `shares/`
- [x] 2.2 `lib.rs`: routes `POST/GET /_admin/v1/shares`, `DELETE /_admin/v1/shares/{id}`, `GET /share/{id}`

## 3. Handler admin + baca

- [x] 3.1 `admin.rs`: create (Write; snapshot dari deployments_for; alias tak dikenal 400), list (Read), revoke (Write) + audit ketiganya
- [x] 3.2 `share.rs` handler baca: auth gateway, format=json vs HTML, 404 untuk absen/revoked/kedaluwarsa/korup + audit read

## 4. Test

- [x] 4.1 E2E: buat → baca HTML memuat alias & upstream, TIDAK memuat secret config (key pool) → snapshot tak berubah setelah config berubah → restart toko baru → share tetap ada → revoke → 404
- [x] 4.2 E2E gate: tanpa auth baca → 401; non-admin (Member) create → 403; kedaluwarsa ter-cover unit

## 5. Verifikasi

- [x] 5.1 `cargo test` penuh hijau (104 unit + 80 e2e + golden + live skip)
- [x] 5.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 5.3 `cargo fmt --check` bersih
- [x] 5.4 `cargo build --release` berhasil
- [x] 5.5 Update docs (04-api-contract share, 11-roadmap, spec, .gitignore)

## Workflow follow-up

- Archive setelah hijau; gerbang akhir Tahap 7 menyusul.
