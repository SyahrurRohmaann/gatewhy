# Proposal — Reload Memperbarui HTTP Client

## Why

Hari ini `reqwest::Client` dibangun sekali saat startup dan disimpan di
`SharedState`. Hot reload hanya menukar config + pool; proxy dan timeout
di `[upstream]` **tidak pernah** berubah tanpa restart — operator yang
mengubah timeout/proxy di config.toml melihat perubahan itu diabaikan
secara diam-diam (kebingungan operasional yang sudah dicatat di
docs/06-config.md sebagai batasan yang harus dinyatakan). Roadmap Tahap 1
poin 7 menuntut salah satu dari dua hal: rebuild saat swap, atau nyatakan
eksplisit tidak didukung. Change ini memilih rebuild — batasan yang
dinyatakan cukup lama.

## What Changes

- `reqwest::Client` menjadi bagian dari state yang dapat di-swap:
  dibangun ulang dari config baru **sebelum** config diaktifkan.
- Bila rebuild gagal (mis. proxy URL tidak valid pada config baru),
  seluruh reload ditolak dan config + client lama tetap melayani —
  memperluas jaminan validate-before-swap yang sudah ada ke client.
- Handler membaca snapshot client per attempt dari state aktif, selaras
  dengan cara `max_retries`/`body_limit_mb` sudah dibaca per request.
- In-flight attempt yang sedang berjalan tetap memakai client lamanya
  sampai selesai (snapshot per attempt); tidak ada yang diputus di tengah.

## Out of Scope

- Mengubah `pool_idle_timeout` (tetap 90 dtk bawaan build).
- Rebuild saat bagian config yang tidak relevan berubah (rebuild selalu
  dilakukan, tapi murah: konstruksi `reqwest::Client` tanpa koneksi).

## Roadmap & ADR

- Tahap roadmap: Tahap 1 poin 7.
- ADR terdampak: tidak ada (memperkuat ADR-0004: swap kini juga atomik
  terhadap client).

## Capabilities

### New Capabilities

- _(tidak ada)_

### Modified Capabilities

- `config`: reload yang valid juga membangun ulang HTTP client
  (proxy + timeout ikut berubah); reload yang gagal membangun client
  ditolak utuh seperti config tidak valid.

## Impact

- Kode: `gateway/src/state.rs`, `gateway/src/config.rs`,
  `gateway/src/proxy.rs`, `gateway/src/main.rs`, `gateway/tests/e2e.rs`.
- API: tidak ada perubahan permukaan API.
- Dependensi: tidak ada baru.
- Test: unit (swap dengan proxy invalid → error, config+client lama
  utuh), e2e (spawn server, swap ke config dengan timeout/proxy berbeda
  yang teramati perilakunya, request berikutnya memakai client baru
  tanpa restart proses).

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
