# Proposal — Error Envelope Penuh

## Why

Error yang dihasilkan gateway sendiri saat ini berbentuk
`{"error":{"message","type"}}` — field `code` dan `param` ala OpenAI
belum ada, sehingga klien yang menangani error secara terprogram tidak
dapat membedakan penyebab tanpa mem-parse teks pesan (docs/04 mencatat
ini sebagai gap P0-remain). Roadmap Tahap 1 poin 8 menuntut envelope penuh.

## What Changes

- Semua error yang **dihasilkan gateway sendiri** memakai envelope lengkap:
  `{"error":{"message","type","code","param"}}` dengan `param` eksplisit
  (`null` bila tidak relevan, nama field penyebab bila ada).
- Pemetaan `code`/`param` deterministik per titik error (lihat design).
- Error **passthrough dari upstream tidak disentuh** — body upstream
  diteruskan apa adanya (keputusan transparansi yang sudah ada).
- Body sintetis untuk upstream kosong (`json_error_body`) ikut memakai
  envelope yang sama dari sisi gateway.

## Out of Scope

- Normalisasi body error upstream (sengaja passthrough, ADR implisit
  lewat change `proxy-error-transparency`).
- Mengubah teks pesan yang sudah ada (kompatibilitas klien yang
  mencocokkan substring pesan tetap aman).

## Roadmap & ADR

- Tahap roadmap: Tahap 1 poin 8.
- ADR terdampak: tidak ada.

## Capabilities

### New Capabilities

- _(tidak ada)_

### Modified Capabilities

- `proxy-routing`: bentuk error gateway-generated menyertakan `code` dan
  `param` ala OpenAI.

## Impact

- Kode: `gateway/src/proxy.rs` (helper envelope + pemetaan call-site),
  `gateway/tests/e2e.rs`.
- API: field tambahan `code`/`param` pada error gateway; tidak ada field
  yang dihilangkan, status HTTP tidak berubah.
- Dependensi: tidak ada.
- Test: unit (bentuk envelope + pemetaan status→code), e2e (401 auth
  membawa code/param yang benar dan tidak menyentuh upstream).

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
