# Proposal — Halaman web lanjutan (Pool, Model, Log, Pengaturan, Providers, Profil, Semantic, Realtime, Share)

## Why

Konsol Papan Pool (`GET /`) sudah hidup dari data asli. Halaman-
halaman desain yang lain (Pool, Model, Log, Pengaturan,
Providers, Provider Detail, Deployments, dan halaman Tahap 7)
belum punya padanan nyata, padahal backend Admin API + metrics
sudah menyediakan semua datanya sejak Tahap 4–7.

## What Changes

Sembilan halaman statis baru di `gateway/web/`, masing-masing
file ter-embed dan disajikan sebagai route nyata, tema Ikeda
yang sama persis, data hidup dari endpoint yang sudah ada:

| Route | File | Sumber data nyata |
|---|---|---|
| `/pool` | pool.html | `/metrics` pool keys + tulis `/_admin/v1/client-keys` (token admin dimasukkan operator per sesi tab, tidak disimpan) |
| `/model` | model.html | `/metrics` requests per alias + `/v1/models` (auth tab yang sama) |
| `/log` | log.html | `/_admin/v1/audit` + usage agregat `/_admin/v1/usage` |
| `/settings` | settings.html | ringkasan dari metrics + usage (jujur: bukan dump config mentah) |
| `/providers` | providers.html | pool keys per deployment dari `/metrics` |
| `/providers/{name}` | provider-detail.html | sama, terfilter deployment terpilih (query `?deployment=`) |
| `/deployments` | deployments.html | circuit + in-flight per deployment dari `/metrics` |
| `/profiles` | profiles.html | agregat provider dari `/metrics` (jujur: profil tidak diekspos endpoint khusus) |
| `/semantic` | semantic.html | penjelas + status dari metrics yang tersedia |
| `/realtime` | realtime.html | penjelas kontrak + status sesi tidak diekspos (dinyatakan) |
| `/share` | share.html | daftar share `/_admin/v1/shares` + buat/cabut (Admin, token tab) + tautan baca |

Prinsip kejujuran yang sama dengan Papan Pool: setiap angka
berasal dari endpoint nyata atau diberi label contoh statis;
tidak ada endpoint/backend baru yang dikarang.

## Out of Scope

- Endpoint khusus baru untuk profil/deployment (halaman menampilkan
  apa yang diekspos metrics/admin yang sudah ada, dinyatakan).
- Penyimpanan token di browser (localStorage dilarang; memori tab saja).

## Roadmap & ADR

- Keputusan operator 2026-12-06: eksekusi frontend hingga tuntas.
- ADR: tidak ada (pola web-console yang sama).

## Capabilities

### Modified Capabilities

- `proxy-routing`: route-route halaman konsol.

## Impact

- Kode: 11 file HTML baru di `gateway/web/`, route di `lib.rs`,
  test e2e per route (200 text/html).
- Test: e2e semua route; smoke tetap hijau.

## Verification

- [x] `cargo test` hijau
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
