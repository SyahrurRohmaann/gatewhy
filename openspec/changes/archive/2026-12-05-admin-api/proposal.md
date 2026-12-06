# Proposal — Admin API (Tahap 4.5)

## Why

Semua perubahan operasional hari ini adalah edit file + hot reload
manual. Tahap 4 poin 5 menuntut Admin API untuk CRUD key/model/
deployment/budget dengan OpenAPI dan audit log — permukaan yang
akhirnya dipakai dashboard frontend. Fondasinya sudah siap:
identitas master, `AppConfig::swap` tervalidasi, dan store usage.

## What Changes

- Namespace `/_admin/v1/...` terproteksi **master key saja**
  (client key biasa → 403; tanpa key → 401):
  - `GET /_admin/v1/client-keys` — daftar (nama, hash terpotong, allowlist, expiry, budget, rate limit; **tidak pernah** plaintext/hash penuh)
  - `POST /_admin/v1/client-keys` — buat key baru; token digenerate (atau diterima), respons menampilkan token **sekali** (`token_once`)
  - `DELETE /_admin/v1/client-keys/{name}` — cabut key
  - `GET/PATCH /_admin/v1/pricing` — baca & perbarui tabel harga
  - `GET /_admin/v1/usage` — snapshot agregat store
  - `GET /_admin/v1/audit` — ring audit mutasi admin (in-memory, terakhir 256)
  - `GET /_admin/v1/openapi.json` — dokumen OpenAPI 3.1 dari tabel route
- Semua mutasi: clone config aktif → modifikasi → `validate()` +
  `swap()` yang sama (gagal build/validasi → config lama utuh, error
  terstruktur). Tidak ada penulisan file dari API (file tetap sumber
  awal; perubahan API berlaku sampai reload berikutnya dari disk —
  dinyatakan eksplisit).
- Audit log: setiap mutasi mencatat `{ts, actor=master, action,
  target, request_id}` ke ring in-memory; dibaca via endpoint audit.

## Out of Scope

- Persistensi mutasi ke file config.toml (operator memutuskan sinkronisasi).
- RBAC multi-admin (poin 9 multi-tenancy).

## Roadmap & ADR

- Tahap roadmap: Tahap 4 poin 5.
- ADR terdampak: tidak ada.

## Capabilities

### Modified Capabilities

- `proxy-routing`: namespace admin terproteksi master.
- `config`: mutasi terprogram lewat jalur swap yang sama.

## Impact

- Kode: modul baru `gateway/src/admin.rs`, `lib.rs` routes, `proxy.rs` tidak berubah jalur datanya.
- API: namespace baru `/_admin/v1/*`.
- Test: e2e (buat key → token bekerja; cabut → 401; non-master → 403; pricing patch terpakai pada biaya; audit memuat aksi).

## Verification

- [ ] `cargo test` hijau
- [ ] `cargo clippy -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
