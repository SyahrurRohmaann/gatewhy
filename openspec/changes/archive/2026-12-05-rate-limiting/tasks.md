# Tasks — Rate Limiting Per Klien

## 1. Skema & bucket

- [x] 1.1 `config.rs`: `RateLimitConfig { requests_per_minute?, tokens_per_minute?, max_concurrency? }` pada client key dan `[auth].rate_limit`; validasi (>0 bila ada)
- [x] 1.2 `ratelimit.rs`: `TokenBucket` murni (try_take/refill dengan now terinjeksi) + `RateLimiter` per identitas (RPM bucket, TPM bucket, semaphore concurrent) — unit test

## 2. Integrasi

- [x] 2.1 `proxy.rs`: setelah auth+allowlist — RPM take (429 bila habis), concurrent permit selama attempt; record usage memotong TPM; header x-ratelimit-* pada respons terlimit & sukses-terkonfigurasi; `Retry-After` pada penolakan
- [x] 2.2 `config.rs`: `RateLimiter` tinggal di `AppConfig` (`Arc`), bucket nama yang masih ada dipertahankan saat swap, yang hilang di-prune (`retain`)

## 3. Test

- [x] 3.1 Unit bucket: kapasitas habis → ditolak dengan retry_after masuk akal; refill seiring waktu; deduct TPM
- [x] 3.2 E2E RPM: limit 2/menit → request ke-3 = 429 `rate_limit_exceeded` + header `x-ratelimit-*` + `Retry-After`, upstream hanya menerima 2
- [x] 3.3 E2E tanpa limit: perilaku lama persis (suite lama hijau tanpa header wajib)

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (67 unit + 53 e2e + live-skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (06-config rate limit, 11-roadmap)

## Workflow follow-up

- Archive setelah hijau; usage store (4.3) memakai identitas yang sama.
