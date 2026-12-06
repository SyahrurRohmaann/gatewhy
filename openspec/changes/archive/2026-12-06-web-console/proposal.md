# Proposal — Web console Papan Pool (frontend nyata pertama)

## Why

Design UI/UX sudah selesai (HTML + FigCraft) dan backend data
sudah ada sejak Tahap 4 (`/metrics`, usage store, snapshot pool).
Yang belum ada adalah halaman yang benar-benar melayani data
asli dari satu binary yang sama, tanpa build step framework.

## What Changes

- Halaman statis `gateway/web/index.html` (dirancang ulang dari
  `design/index.html` dengan tema Ikeda yang sama persis) di-embed
  ke binary via `include_str!` dan disajikan di `GET /`.
- Data hidup dari endpoint yang sudah ada — tanpa endpoint baru:
  - `/healthz` → strip status "GATEWAY OK" / jumlah key sehat
    (dari `gatewhy_pool_keys` available/total di `/metrics`).
  - `/metrics` → tabel pool (nama key ter-mask tidak tersedia di
    metrics — yang ada adalah `key` label = nama ter-resolve;
    status available/cooldown/retired dari state label),
    counter request/token per alias untuk panel MODEL & ALIAS,
    in-flight per deployment bila ada.
- Refresh otomatis tiap 5 detik; kegagalan fetch menampilkan
  status "GATEWAY TAK TERJANGKAU" pada strip (bukan mock diam-diam).
- Semua angka adalah data asli proses ini; footer menyatakan
  sumbernya. Tombol tulis tetap "SEGERA" (Admin API sudah ada
  untuk client-keys/pricing — tulis UI menyusul change berikutnya).

## Out of Scope

- Halaman Pool/Model/Log/Pengaturan/Providers sebagai route
  terpisah (menyusul dengan pola yang sama).
- Framework build (npm/vite): satu file HTML + inline script.

## Roadmap & ADR

- Keputusan operator 2026-12-06: frontend nyata setelah Git checkpoint.
- ADR: tidak ada (pilihan stack tercatat di DESIGN.md sebagai
  HTML statis ter-embed; framework menyusul bila multihalaman).

## Capabilities

### Modified Capabilities

- `proxy-routing`: route `GET /` menyajikan konsol.

## Impact

- Kode: `gateway/web/index.html` (baru), `gateway/src/lib.rs`
  (route + include_str), test e2e route `/` = 200 text/html.
- Test: e2e route; smoke tetap hijau.

## Verification

- [x] `cargo test` hijau
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
