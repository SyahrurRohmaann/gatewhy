# Tasks — Timeout TTFT & Idle Stream (6c)

## 1. Config

- [x] 1.1 `config.rs`: field `stream_ttft_timeout_secs`/`stream_idle_timeout_secs` (u64, default 0 = mati) di UpstreamConfig + Default + serde; tanpa validasi tambahan (0 valid)

## 2. Relay

- [x] 2.1 `proxy.rs`: `StreamTimeouts` struct; deadline dinamis per tunggu (TTFT sebelum byte pertama, idle sesudahnya; heartbeat di bawah ambang); timeout terlampaui → event error terminal yang sudah ada + break tanpa `[DONE]`/usage; semua mode (teks & framed) berlaku. Parameter relay digabung struct (`RelayParams`/`RelayStreamCtx`) demi limit argumen clippy
- [x] 2.2 `relay_stream` + titik baca config: teruskan timeout dari snapshot `[upstream]` yang sama dengan heartbeat (semua 6 titik ForwardTiming)

## 3. Test

- [x] 3.1 E2E TTFT: upstream diam 2.5s sebelum byte pertama, ttft=1 → klien menerima error terminal dalam ~1s, tanpa chunk/[DONE]
- [x] 3.2 E2E idle: chunk pertama lalu diam 30s, idle=1 → chunk pertama sampai, lalu error terminal, tanpa `[DONE]`
- [x] 3.3 E2E regresi: timeout mati (0) perilaku lama persis (heartbeat ping tetap muncul pada jeda 1.2s); stream normal tidak berubah

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (92 unit + 73 e2e + golden + live skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (06-config timeout stream, 11-roadmap, spec proxy-routing + config.example)

## Workflow follow-up

- Archive setelah hijau; Tahap 6 selebihnya (cluster/dll) hanya bila kebutuhan nyata muncul.
