# Proposal — Graceful Shutdown

## Why

Proses gateway saat ini disajikan dengan `axum::serve(listener, app).await`
tanpa penanganan sinyal: SIGTERM dari supervisor/container membunuh proses
seketika, memutus stream SSE yang sedang mengalir ke klien dan mengabaikan
task background (watcher + health probe) begitu saja. Roadmap Tahap 1 poin 5
menuntut `with_graceful_shutdown` yang menunggu stream aktif — sehingga
deploy/restart tidak lagi memotong jawaban pengguna setengah jalan.

## What Changes

- **Sinyal terminasi**: proses menunggu SIGINT (Ctrl-C) dan, di platform
  Unix, SIGTERM. Sinyal pertama memicu shutdown anggun.
- **Drain koneksi aktif**: `axum::serve(...).with_graceful_shutdown(...)`
  berhenti menerima koneksi baru dan menunggu handler/stream yang sedang
  berjalan selesai (termasuk relay SSE) sebelum proses berakhir.
- **Background task berhenti rapi**: watcher config dan health probe
  menerima sinyal berhenti yang sama dan berhenti bersama proses,
  bukan tertinggal sebagai task yatim.
- **Log jelas**: satu event `info!` saat shutdown dimulai dan satu saat
  server berhenti, keduanya tanpa data sensitif.

## Out of Scope

- Batas waktu paksa (force-kill setelah N detik drain): perilaku
  supervisor (Docker/systemd `timeout_stop_sec`) tetap menjadi batas
  luarnya; gateway tidak mengarang timer sendiri di change ini.
- Reload client saat swap (poin 7) — tidak disentuh.

## Roadmap & ADR

- Tahap roadmap: Tahap 1 poin 5.
- ADR terdampak: tidak ada.

## Capabilities

### New Capabilities

- _(tidak ada)_

### Modified Capabilities

- `config`: watcher dapat dihentikan secara kooperatif bersama proses.
- `proxy-routing`: server berhenti menerima koneksi baru saat shutdown
  dimulai, tetapi menyelesaikan respons/stream yang sedang berjalan.

## Impact

- Kode: `gateway/src/main.rs`, `gateway/src/config.rs` (watcher),
  `gateway/src/health.rs` (probe), `gateway/tests/e2e.rs` (test drain).
- API: tidak ada perubahan permukaan API.
- Dependensi: tidak ada baru (`tokio::signal` sudah termasuk tokio full;
  `tokio::sync::watch` untuk token berhenti).
- Test: e2e drain — stream lambat yang sedang berjalan tetap selesai
  setelah sinyal shutdown dipicu di harness serve; listener berhenti
  menerima koneksi baru. Unit: future sinyal tidak mudah diunit secara
  deterministik lintas platform — dibuktikan via jalur serve yang sama
  di e2e dengan `tokio::sync::watch`/ctrl-c yang disimulasikan.

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
