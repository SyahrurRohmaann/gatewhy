# Proposal — Otomasi: CI, Docker, Supply-Chain, Benchmark

## Why

Tahap 1 poin 10 belum terpenuhi: tidak ada CI, tidak ada Dockerfile,
tidak ada gerbang supply-chain (`cargo audit`/`cargo deny`), toolchain
tidak terpin, dan tidak ada benchmark/load-test awal. Tanpa ini,
regresi kualitas (fmt/clippy/test) dan kerentanan dependensi/lisensi
hanya tertangkap bila seseorang ingat menjalankannya secara manual.
Change ini menutup poin terakhir Tahap 1 secara utuh.

## What Changes

- **Dockerfile multi-stage** di root: build Rust 1.98 slim (cache mount
  registry+target), runtime debian-slim dengan CA certificates, user
  non-root 10001, config di-mount read-only, secret hanya via env.
- **`.dockerignore`** mencegah target/, artefak design, dan semua file
  secret masuk konteks build/image.
- **`rust-toolchain.toml`** mem-pin channel 1.98.0 + komponen
  rustfmt/clippy untuk lokal, CI, dan Docker.
- **CI** (`.github/workflows/ci.yml`): fmt check, clippy `-D warnings`,
  test `--locked`, bench compile-check; job `cargo audit` + `cargo deny`;
  job Docker build + smoke; job secret-scan gitleaks.
- **`deny.toml`**: kebijakan advisories/licenses/bans/sources cargo-deny
  agar gerbang CI deterministik.
- **Benchmark awal**: `gateway/benches/proxy_bench.rs` (criterion) —
  request chat non-streaming end-to-end via router terhadap fake
  upstream in-process.
- **Load smoke**: `tools/smoke/smoke_test.py` — menjalankan image/binary,
  memverifikasi health/models/chat, lalu beban kecil terukur dan gagal
  keras bila ada error.

## Out of Scope

- Multi-arch image publishing / rilis otomatis (butuh kebutuhan rilis).
- Base image distroless/musl statis (glibc saat ini cukup).
- Load test skala besar / criterion sebagai gerbang numerik di CI
  (bench di CI hanya compile-check; angka dibaca manusia).

## Roadmap & ADR

- Tahap roadmap: Tahap 1 poin 10 (penutup Tahap 1).
- ADR terdampak: tidak ada.

## Capabilities

### New Capabilities

- _(tidak ada)_

### Modified Capabilities

- `config`: _(tidak ada perubahan perilaku runtime — artefak operasional saja)_

## Impact

- Kode: `Dockerfile`, `.dockerignore`, `rust-toolchain.toml`, `deny.toml`,
  `.github/workflows/ci.yml`, `gateway/benches/proxy_bench.rs`,
  `tools/smoke/smoke_test.py`, dev-dependency criterion.
- API: tidak ada.
- Dependensi: criterion (dev-only). Deny policy mengizinkan
  `CDLA-Permissive-2.0` untuk CA roots rustls-webpki.
- Test: bench compile-check di CI; smoke script sebagai test operasional.

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
- [ ] `cargo audit` 0 kerentanan; `cargo deny check` ok
- [ ] `cargo bench --no-run` terkompilasi; smoke binary-local hijau
