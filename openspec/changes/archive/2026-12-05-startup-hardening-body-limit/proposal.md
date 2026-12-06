# Proposal — Startup Hardening & Body Limit Tunggal

## Why

Tiga utang kecil Tahap 1 masih hidup di kode: (1) batas body request berlaku
**ganda** — `RequestBodyLimitLayer` dari config di router DAN konstanta
`16 * 1024 * 1024` hardcode di handler `chat_completions` — sehingga menaikkan
`[server].body_limit_mb` tanpa mengubah kode tidak berpengaruh; (2) dua
`expect` di `build_client` (proxy URL invalid, gagal membangun client) mematikan
proses dengan panic alih-alih error terstruktur yang bisa diuji; (3) larangan
`unsafe` hanya konvensi, belum ditegakkan compiler. Ketiganya murah diperbaiki
dan merupakan prasyarat bersih sebelum pekerjaan Tahap 1 yang lebih besar
(streaming hardening, Retry-After).

## What Changes

- Satu sumber kebenaran batas body: `server.body_limit_mb` (MiB). Router tidak
  lagi memasang `RequestBodyLimitLayer` statis; handler membaca limit dari
  config aktif per request, sehingga perubahan `body_limit_mb` ikut berlaku
  saat hot reload.
- `build_client` mengembalikan `Result<reqwest::Client, BuildClientError>`;
  `main` menangani error secara eksplisit (log + exit 1) alih-alih panic.
- `lib.rs` memakai `#![forbid(unsafe_code)]`.

## Out of Scope

- Rebuild `reqwest::Client` (proxy + timeout) saat hot reload — tetap
  perilaku startup-only (roadmap Tahap 1 poin 7, change terpisah).
- Penutupan formal Tahap 0 (change spec drift `prompt-injection`) dan
  inisialisasi Git — tindak lanjut setelah change ini terverifikasi.
- CI, Docker, `cargo audit`/`cargo deny`, pin toolchain (poin 10 tahap 1).

## Roadmap & ADR

- Tahap roadmap: Tahap 1 (hardening jalur yang ada) — poin 6 (body limit
  tunggal), poin 9 (`expect` startup + `forbid(unsafe_code)`).
- ADR terdampak: tidak ada (tidak mengubah ADR-0001..0006).

## Capabilities

### New Capabilities

- _(tidak ada)_

### Modified Capabilities

- `config`: `body_limit_mb` wajib ≥ 1 (0 ditolak validasi); batas body
  berlaku dari config aktif termasuk setelah hot reload.
- `proxy-routing`: request dengan body melebihi batas aktif ditolak 413
  sebelum menyentuh upstream; startup gagal dengan error terstruktur
  (bukan panic) bila proxy URL/client tidak valid.

## Impact

- Kode: `gateway/src/lib.rs`, `gateway/src/config.rs`, `gateway/src/proxy.rs`,
  `gateway/src/main.rs`, `gateway/tests/e2e.rs`.
- API: tidak ada perubahan permukaan API; body yang melewati limit kini
  ditolak berdasarkan config (sebelumnya efektif = min(config, 16 MiB hardcode)).
- Dependensi: `tower-http` tidak lagi dipakai untuk limit (layer dihapus);
  dependensi dibiarkan di `Cargo.toml` sampai change berikutnya bila masih
  dipakai tempat lain (diperiksa saat implementasi).
- Test: unit baru (validasi limit 0, proxy URL invalid → error bukan panic);
  e2e baru (body > limit kecil ditolak 413 tanpa menyentuh upstream; setelah
  swap config dengan limit lebih besar, request yang sama lolos).

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
