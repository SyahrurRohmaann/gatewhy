# Proposal — Login konsol + share publik

## Why

Keputusan operator 2026-12-06: membuka `/` (konsol) harus login
dulu; halaman `/share/{unique-id}` sebaliknya **publik** — bisa
diakses semua orang tanpa login. Saat ini kebalikannya sebagian:
halaman konsol terbuka siapa saja (data sensitifnya tidak,
karena `/metrics` lokal), dan halaman share justru menuntut
auth gateway.

## What Changes

- **Login konsol**: `GET /login` — form token (master atau client
  key yang valid). Berhasil → cookie sesi `gw_session`
  (HttpOnly, SameSite=Lax, Path=/) berisi token sesi acak yang
  dipetakan server-side ke identitas (`AppConfig` in-memory map,
  kedaluwarsa 24 jam). Semua route konsol (`/`, `/pool`, `/model`,
  `/log`, `/settings`, `/providers`, `/deployments`, `/profiles`,
  `/semantic`, `/realtime`, `/share` (halaman admin), dan
  `/assets/*`) memerlukan sesi valid; tanpa sesi → redirect
  `302 /login?next=<path-asal>` untuk navigasi browser,
  dan halaman login itu sendiri publik.
- `POST /login` memvalidasi token dengan `auth::authenticate`
  yang sudah ada (termasuk expiry client key) — gagal → 401
  dengan pesan generik (tanpa membedakan token salah vs kedaluwarsa).
- `POST /logout` menghapus sesi server-side + cookie expired.
- **Share publik**: `GET /share/{unique-id}` tidak lagi menuntut
  auth. Snapshot tidak berubah isinya (tetap bebas-secret);
  konsekuensinya dinyatakan di docs: siapa pun yang tahu ID
  dapat membaca snapshot. Pembuatan/pencabutan tetap Admin-only.
- API JSON (`/v1/*`, `/_admin/v1/*`, `/metrics`, `/healthz`)
  **tidak berubah**: Bearer seperti sebelumnya. Sesi konsol
  tidak pernah diterima sebagai credential API.

## Out of Scope

- Password pengguna (SSO/OIDC) — login memakai token gateway yang sudah ada.
- CSRF token terpisah — SameSite=Lax + cookie hanya untuk GET halaman; aksi tulis tetap butuh header Authorization dari form (token per tab), bukan cookie sesi.

## Roadmap & ADR

- Keputusan operator 2026-12-06.
- ADR: tidak ada (perluasan permukaan web-console).

## Capabilities

### Modified Capabilities

- `proxy-routing`: gerbang login konsol + share publik.

## Impact

- Kode: `auth.rs`/`config.rs` (session store di AppConfig), `lib.rs` (middleware sesi untuk route konsol + handler login/logout), `share.rs` (baca publik), halaman login statis `gateway/web/login.html`.
- Test: e2e — tanpa cookie `/` → 302 ke /login; login salah → 401; login benar → cookie + `/` 200; `/share/{id}` tanpa auth → 200; share tak dikenal → 404; logout → sesi mati.

## Verification

- [x] `cargo test` hijau
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
