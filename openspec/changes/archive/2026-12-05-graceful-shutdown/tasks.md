# Tasks — Graceful Shutdown

## 1. Mekanisme shutdown

- [x] 1.1 `main.rs`: buat kanal berhenti (`tokio::sync::watch<bool>` di `shutdown.rs`), future `shutdown_signal` (ctrl_c + SIGTERM unix + kanal), teruskan salinan receiver ke watcher dan health probe; verifikasi build
- [x] 1.2 `main.rs`: `axum::serve(...).with_graceful_shutdown(shutdown_signal(rx)).await` + log selesai; verifikasi e2e (task 3.1)

## 2. Background task berhenti rapi

- [x] 2.1 `health.rs`: `spawn(state, interval, shutdown_rx)` — `select!` tick vs kanal; berhenti saat kanal true
- [x] 2.2 `config.rs` `spawn_watcher`: terima `shutdown_rx`; watcher ditahan di dalam task yang menunggu kanal, lalu drop watcher saat berhenti (pengganti loop-tidur yatim)

## 3. Test

- [x] 3.1 E2E drain: server nyata dengan graceful shutdown terkendali test; stream lambat (chunk, jeda, `[DONE]`) tetap selesai utuh setelah pemicu shutdown; koneksi baru setelah pemicu ditolak/gagal tersambung
- [x] 3.2 (inspeksi) tidak ada `tokio::spawn` yatim baru; semua task background menerima kanal berhenti yang sama; unit `shutdown` (trigger/wait/roundtrip)

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (51 unit + 28 e2e)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs naratif (docs/11-roadmap.md)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change (specs pindah ke openspec/specs/, proposal+design+tasks ke openspec/changes/archive/).
