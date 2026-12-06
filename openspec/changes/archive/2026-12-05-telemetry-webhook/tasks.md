# Tasks — Exporter Webhook Generik

## 1. Modul & config

- [x] 1.1 `telemetry.rs`: `TelemetryQueue` (antrean mpsc terbatas, drop counter) + `spawn_exporter` POST JSON per event — unit test antrean
- [x] 1.2 `config.rs`: `[telemetry] { webhook_url?, timeout_secs=5, queue_capacity=256 }` + validasi URL http(s) & queue/timeout ≥ 1

## 2. Integrasi

- [x] 2.1 `proxy.rs`: `UsageLogCtx.record` juga enqueue event (try_send, tidak pernah blokir) — e2e
- [x] 2.2 `main.rs`: spawn task exporter sekali saat startup bila URL disetel (URL dari reload berlaku pada restart berikutnya — dinyatakan)

## 3. Test

- [x] 3.1 Unit: antrean penuh membuang tanpa blokir (drop terhitung); payload tanpa field body
- [x] 3.2 E2E: webhook fake menerima tepat satu POST JSON berisi field usage setelah satu request selesai; task latar berhenti saat kanal ditutup

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (77 unit + 59 e2e + live-skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (06-config telemetry, 11-roadmap)

## Workflow follow-up

- Archive setelah hijau; OTLP/vendor menyusul bila dibutuhkan.
