# Tasks — Retry-After & Backoff Antar-Attempt

## 1. Config

- [x] 1.1 `config.rs`: kunci baru `[upstream].max_cooldown_secs` (default 1800), `retry_backoff_base_ms` (default 100), `retry_backoff_max_ms` (default 2000) + validasi (> 0, max_ms >= base_ms); verifikasi unit test validasi baru (task 3.3)

## 2. Pool & parsing

- [x] 2.1 `pool.rs`: `Outcome::RateLimited { retry_after: Option<Duration> }`; `report` menerima `max_cooldown: Duration`; durasi = min(max(tangga, retry_after), max_cooldown); verifikasi unit test resolusi (task 3.1)
- [x] 2.2 `proxy.rs`: `parse_retry_after(&HeaderMap) -> Option<Duration>` (delta-detik saja); `forward` meneruskannya lewat `ForwardResult::RateLimited`; verifikasi unit test parsing (task 3.2)
- [x] 2.3 `proxy.rs`: jeda antar-attempt (full jitter, cap eksponensial) dari kunci config aktif; tidak setelah attempt terakhir/sukses/fail-fast

## 3. Test

- [x] 3.1 Unit `pool`: `Retry-After` lebih besar dari tangga menang; lebih kecil kalah; keduanya dijepit `max_cooldown`; tanpa header = tangga lama (test lama tetap hijau)
- [x] 3.2 Unit `proxy`: parsing tabel — `"120"` → 120 dtk; `" 45 "` → 45 dtk; HTTP-date → None; `"abc"` → None; header absen → None; `"0"` → 0 dtk
- [x] 3.3 Unit `config`: `max_cooldown_secs = 0` ditolak; `retry_backoff_max_ms < base_ms` ditolak; default terapkan
- [x] 3.4 E2E: pool 1 key, fake upstream balas 429 + `Retry-After: 2` — request pertama menerima 429 asli; request kedua segera tidak menembak upstream (key cooldown; permukaan 503 pool-kosong sesuai spec) dan upstream hanya menerima 1 panggilan; setelah cap expiry upstream dihubungi lagi
- [x] 3.5 E2E: fake upstream balas 500 sekali lalu 200 — request berakhir 200 setelah tepat satu retry; panggilan kedua tidak mendahului yang pertama (asersi urutan + status akhir, bukan durasi jitter persis)

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (45 unit + 16 e2e)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs naratif (docs/06-config.md, docs/07-routing-resilience.md, docs/11-roadmap.md)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change (specs pindah ke openspec/specs/, proposal+design+tasks ke openspec/changes/archive/).
