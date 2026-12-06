# Tasks — Streaming Hardening

## 1. Config

- [x] 1.1 `config.rs`: kunci baru `[upstream].stream_heartbeat_secs` (default 15) + validasi `>= 1`; verifikasi unit test validasi (task 3.1)

## 2. Proxy

- [x] 2.1 `proxy.rs` `relay_stream`: tambah header `X-Accel-Buffering: no`; teruskan `heartbeat: Duration` dari snapshot config ke `rewrite_sse`
- [x] 2.2 `proxy.rs` `rewrite_sse`: baca chunk dengan `tokio::time::timeout(heartbeat, next())`; timeout → yield `: ping\n\n`; error upstream → yield satu event error terstruktur lalu break; verifikasi e2e (task 3.2–3.4)
- [x] 2.3 Pastikan tidak ada task lepas yang memegang stream (cancel = drop body); verifikasi e2e disconnect (task 3.5)

## 3. Test

- [x] 3.1 Unit `config`: `stream_heartbeat_secs = 0` ditolak; default 15 terapkan
- [x] 3.2 E2E: respons streaming membawa `X-Accel-Buffering: no`
- [x] 3.3 E2E heartbeat: upstream menunda chunk pertama; dengan heartbeat 1 dtk klien menerima `: ping` sebelum data pertama; stream tetap berakhir normal dengan `[DONE]`
- [x] 3.4 E2E error mid-stream: upstream mengirim satu chunk valid lalu stream error (drop koneksi di tengah) — klien menerima chunk valid, lalu event `data: {"error":...}`, tanpa `[DONE]`
- [x] 3.5 E2E disconnect: upstream stream menggantung dan mencatat pembatalan; klien gateway membaca sebagian lalu disconnect; handler upstream selesai dibatalkan dalam < ~3 dtk
- [x] 3.6 E2E fragmen tool_calls: chunk dengan `delta.tool_calls[0].function.arguments` terfragmentasi diteruskan; reassembling arguments dari output menghasilkan string asli, hanya `model` berubah

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (46 unit + 21 e2e)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs naratif (docs/06-config.md, docs/08-streaming.md, docs/11-roadmap.md)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change (specs pindah ke openspec/specs/, proposal+design+tasks ke openspec/changes/archive/).
