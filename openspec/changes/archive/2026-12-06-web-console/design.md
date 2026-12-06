# Design — Web console Papan Pool

## Context

Satu binary, tanpa build step: aset frontend adalah file di
samping source (`gateway/web/index.html`) yang di-embed dengan
`include_str!` — pola yang sama dengan golden files. Tidak ada
routing SPA: satu halaman, section-section seperti design/index.html.

## Decisions

### 1. Route `GET /` menyajikan HTML ter-embed

Handler kecil di `lib.rs`: `Html(include_str!("../web/index.html"))`.
`/` tidak bertabrakan dengan path lain yang ada. Security
headers diterapkan seperti respons gateway lain.

### 2. Data dari `/metrics` + `/healthz` apa adanya

Format Prometheus text game ini stabil dan teruji di `metrics.rs`:
- `gatewhy_pool_keys{deployment,state,key} 1` → baris pool.
  Nama key di label adalah nama ter-resolve (`dep/name` atau
  nama polos untuk implisit) — **bukan secret**, tidak pernah
  hash/key mentah. Masking `sk-…xxxx` tidak tersedia dari
  metrics; halaman menampilkan nama apa adanya (label ini memang
  dirancang terekspos ke scraper lokal).
- `gatewhy_requests_total{client,alias,upstream_model}` → panel
  MODEL & ALIAS (agregat per alias, jumlahkan antar client).
- `gatewhy_deployment_in_flight{deployment}` → strip bila ada.
- `/healthz` 200 → strip OK; gagal → strip "TAK TERJANGKAU".

Parsing di browser: split baris, abaikan `#`, regex per nama
seri. Tidak ada dependensi.

### 3. Refresh & keadaan gagal

`setInterval 5s` fetch ulang; gagal fetch mempertahankan data
terakhir yang tampil + strip berubah menjadi tak-terjangkau
(jujur, bukan mock). Field canvas tetap memakai data deterministik
yang sama dengan design (representasi trafik, diberi label demo
di caption seperti sebelumnya).

### 4. Field canvas

Dipakai ulang dari design/index.html tanpa perubahan
(220 bar + sine + onset marker), deterministik, menghormati
`prefers-reduced-motion` dengan frame statis satu kali.

## Risks / Trade-offs

- `/metrics` unauthenticated (local-trust yang sudah ada) —
  halaman konsol mewarisi model kepercayaan yang sama; dinyatakan
  di docs/09 dan footer tidak mengklaim aman untuk internet.
- Satu file HTML membatasi pertumbuhan; halaman berikut (Pool,
  Model, …) akan menjadi file terpisah di `gateway/web/` dengan
  route masing-masing, pola yang sama.
