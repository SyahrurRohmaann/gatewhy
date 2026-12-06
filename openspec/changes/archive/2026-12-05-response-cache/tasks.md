# Tasks — Cache Exact-Match In-Memory

## 1. Store & config

- [x] 1.1 `cache.rs`: `ResponseCache` (get/put TTL + eviksi urutan-insert, waktu terinjeksi) — unit test
- [x] 1.2 `config.rs`: `[cache] { enabled=false, ttl_secs=300, max_entries=1024 }` + validasi (>0 bila enabled); `AppConfig.response_cache` (dipertahankan melewati swap)

## 2. Integrasi

- [x] 2.1 `proxy.rs`: di `run_attempts` per deployment — sebelum attempts, hit→sajikan (+record usage dari cache, key_name="cache"); miss→attempt seperti biasa dan simpan respons 2xx non-streaming (body dibaca ulang lalu dibangun ulang); header `x-cache` HIT/MISS bila cache aktif

## 3. Test

- [x] 3.1 Unit cache: put/get, kedaluwarsa via now terinjeksi, eviksi kunci tertua saat penuh
- [x] 3.2 E2E: dua request identik → upstream menerima 1 panggilan, kedua `x-cache: HIT`; request berbeda → `x-cache: MISS` dan panggilan upstream baru
- [x] 3.3 E2E cache mati (default): suite lama hijau tanpa header x-cache

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (73 unit + 57 e2e + live-skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (06-config cache, 11-roadmap)

## Workflow follow-up

- Archive setelah hijau; Redis/cluster adalah Tahap 6.
