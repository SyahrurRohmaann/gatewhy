# Tasks — Otomasi: CI, Docker, Supply-Chain, Benchmark

## 1. Artefak container & toolchain

- [x] 1.1 `Dockerfile` multi-stage (build rust:1.98-slim → runtime non-root) + `.dockerignore` (target, artefak, secret)
- [x] 1.2 `rust-toolchain.toml` pin 1.98.0 + rustfmt/clippy

## 2. Supply-chain

- [x] 2.1 `deny.toml` kebijakan advisories/licenses/bans/sources; CDLA-Permissive-2.0 diizinkan dengan alasan (rustls-webpki CA roots)
- [x] 2.2 Verifikasi lokal: `cargo audit` 0 kerentanan (1 unmaintained warning `instant` via criterion dev-dep); `cargo deny check` ok semua kategori

## 3. CI & benchmark & smoke

- [x] 3.1 `.github/workflows/ci.yml`: fmt+clippy+test --locked+bench compile-check; job audit/deny; job docker+smoke; job gitleaks
- [x] 3.2 `gateway/benches/proxy_bench.rs` criterion (chat non-streaming end-to-end) — terkompilasi, bench singkat ~269µs median lokal
- [x] 3.3 `tools/smoke/smoke_test.py`: health/models/chat + load kecil; hijau terhadap binary release (30 req, 0 error)

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (53 unit + 30 e2e)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs naratif (docs/09, docs/10, docs/02, docs/11, README)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change (specs pindah ke openspec/specs/, proposal+design+tasks ke openspec/changes/archive/).
