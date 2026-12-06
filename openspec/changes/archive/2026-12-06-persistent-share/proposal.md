# Proposal — Share persisten (Tahap 7e)

## Why

Operator membutuhkan halaman `/share/{unique-id}` yang hanya
dapat dibuat oleh admin, berisi “combo” konfigurasi (alias/model/
deployment) yang dapat dibagikan internal — dan **tetap berlaku
setelah gateway restart** (keputusan operator 2026-12-06).

## What Changes

- **Store persisten file JSON** di `[share].data_dir`
  (default `./shares`, relatif terhadap direktori kerja):
  satu file per share `<id>.json`, ditulis atomik
  (tulis-temp + rename), dibaca saat startup dan saat diakses
  (cache memori boleh, tetapi file adalah kebenaran — restart
  membaca ulang).
- **Pembuatan hanya Admin** (`AdminAccess::Write`: master atau
  role admin):
  `POST /_admin/v1/shares` body `{aliases: [...], title?,
  expires_in_days?}` → snapshot immutable dari konfigurasi
  **non-rahasia** untuk alias-alias itu (provider tanpa keys,
  deployment tanpa keys/env, tanpa system_prompt operator,
  tanpa token apa pun). Respons 201 `{id, url, expires_at}`.
- **Pencabutan hanya Admin**: `DELETE /_admin/v1/shares/{id}`
  menghapus file; share yang dicabut/kedaluwarsa → 404.
  `GET /_admin/v1/shares` (Read) mendaftar share yang ada.
- **Halaman baca**: `GET /share/{id}` memerlukan auth gateway
  yang valid (identitas apa pun yang terautentikasi; bukan
  capability publik) dan merender **HTML statis** dari snapshot
  (tanpa JS eksternal, tanpa secret). JSON juga tersedia di
  `GET /share/{id}` dengan `Accept: application/json`? —
  **Keputusan**: satu representasi saja: `?format=json` untuk
  JSON, default HTML. (Dinyatakan.)
- ID: 128-bit acak hex (32 char), generated dari RNG ter-seed
  waktu seperti token client-key yang sudah ada.
- Semua pembuatan/pencabutan/pembacaan dicatat audit
  (`share.create`, `share.revoke`, `share.read` — read hanya
  actor tanpa target sensitif; target = id share).
- **Tidak ada import/apply** di 7e (baca saja) — import dengan
  preview-diff adalah pekerjaan lanjutan yang dinyatakan.

## Out of Scope

- Share publik tanpa auth (link sebagai capability).
- Import bundle menjadi konfigurasi aktif.
- Sinkronisasi multi-instance (store file per instance;
  cluster menyusul bersama mode cluster).

## Roadmap & ADR

- Tahap roadmap: Tahap 7 langkah e. Keputusan operator 2026-12-06.
- ADR: tidak ada ADR baru (file store mengikuti pola config).

## Capabilities

### Modified Capabilities

- `config`: section `[share] { data_dir }`.
- `proxy-routing`: endpoint share create/list/revoke + halaman baca.

## Impact

- Kode: `share.rs` (baru: store + snapshot + render), `admin.rs`
  (handler create/list/revoke memakai pola yang ada), `lib.rs`
  (routes), `config.rs` (`[share]` + validasi data_dir).
- Test: e2e buat→baca (HTML memuat alias, tidak memuat secret
  config), restart (store baru atas dir sama → share tetap ada),
  revoke → 404, non-admin create → 403, tanpa auth baca → 401,
  kedaluwarsa → 404, snapshot tidak berubah saat config berubah
  setelah pembuatan.

## Verification

- [x] `cargo test` hijau
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
