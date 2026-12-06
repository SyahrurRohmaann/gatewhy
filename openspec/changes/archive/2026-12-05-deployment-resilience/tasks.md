# Tasks — Resiliensi Deployment

## 1. Config

- [x] 1.1 `config.rs`: `CircuitConfig { failure_threshold=5, open_secs=30 }` opsional per deployment + `request_timeout_secs`/`connect_timeout_secs` opsional; validasi (>0); `ResolvedDeployment` membawa breaker + timeouts — unit test

## 2. Breaker di pool

- [x] 2.1 `pool.rs`: state breaker per deployment di `PoolState`; `report_in` memperbaruinya (sukses reset; gagal ++ dan membuka pada threshold); `has_available`/`select_in` mensyaratkan sirkuit tertutup; kegagalan transport dicatat lewat `record_deployment_failure` — unit test
- [x] 2.2 `proxy.rs`: timeout efektif deployment diteruskan ke `forward` (RequestBuilder.timeout; connect timeout per-deployment dinyatakan sebagai batas karena setup koneksi milik client bersama)

## 3. Test

- [x] 3.1 Unit pool: threshold tercapai → deployment tidak eligible; sukses me-reset dan menutup; kegagalan transport terhitung
- [x] 3.2 Unit config: circuit/timeout invalid (0) ditolak; nilai ter-parse ke ResolvedDeployment
- [x] 3.3 E2E: deployment pertama selalu 500 dengan threshold 2 → setelah sirkuit terbuka, counter A berhenti naik dan semua request dilayani B

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (60 unit + 48 e2e + live-skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (06-config, 11-roadmap Tahap 3 selesai)

## Workflow follow-up

- Archive setelah hijau; berikutnya Tahap 4 fondasi P1.
