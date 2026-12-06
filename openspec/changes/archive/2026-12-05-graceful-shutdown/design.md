# Design — Graceful Shutdown

## Context

`main` memanggil `spawn_watcher` (task yatim yang menahan `notify`
watcher selamanya) dan `health::spawn` (loop ticker tanpa henti), lalu
`axum::serve(listener, app).await` tanpa argumen shutdown. Tidak ada
penanganan sinyal sama sekali; `let _ =` membuang hasil serve.

## Goals / Non-Goals

**Goals:**
- SIGINT/SIGTERM memulai drain: tidak ada koneksi baru, stream aktif
  selesai, lalu proses berakhir dengan log yang jelas.
- Watcher dan health probe berhenti bersama proses (tidak ada kerja
  tertinggal setelah serve selesai).

**Non-Goals:**
- Timer force-stop internal (domain supervisor).
- Dua tahap sinyal (tekan dua kali untuk paksa) — perilaku proses
  dihentikan oleh supervisor sebagai lapis kedua cukup untuk sekarang.

## Decisions

### 1. Satu future shutdown untuk semua konsumen

`main` membuat kanal `tokio::sync::watch<bool>` (atau `Notify`
sekali-pakai) `shutdown_rx`. Future `shutdown_signal(shutdown_rx)`:
- menunggu perubahan kanal menjadi `true`, ATAU
- `tokio::signal::ctrl_c()`, ATAU (unix) SIGTERM via
  `tokio::signal::unix::signal(SignalKind::terminate())`.

Sinyal pertama (dari mana pun) men-set kanal, sehingga:
- `with_graceful_shutdown(shutdown_signal(...))` mulai drain;
- health probe `select!` antara tick dan perubahan kanal → break;
- watcher: pemegang watcher direfaktor menjadi task yang menahan
  watcher di dalam `select!` yang sama dan me-drop-nya saat berhenti
  (drop `notify::RecommendedWatcher` menghentikan pemantauan).

Alternatif ditolak:
- *`tokio_util::sync::CancellationToken`*: dependensi sudah ada
  (`tokio-util` dengan feature `codec`, bukan `sync`) — menambah
  feature hanya untuk token kecil tidak sebanding dengan `watch`
  bawaan tokio yang sudah tersedia.
- *Dua future shutdown terpisah untuk serve dan task*: berisiko
  urutan berhenti tak konsisten.

### 2. `with_graceful_shutdown` pada serve yang sama

`axum::serve(listener, app).with_graceful_shutdown(fut).await`;
hasil serve di-log (error) alih-alih dibuang diam-diam.

### 3. Test drain memakai jalur serve nyata

E2E baru menjalankan server sungguhan (`TcpListener` + `axum::serve`
dengan `with_graceful_shutdown` yang dikendalikan test melalui kanal
yang sama dengan produksi), membuka stream lambat, memicu shutdown,
lalu menegaskan: (a) stream yang berjalan selesai dengan `[DONE]`,
(b) koneksi baru ditolak setelah shutdown dimulai. Mekanisme produksi
`shutdown_signal` diuji sejauh keterjangkauan lintas platform:
kavling sinyal OS asli di Windows tidak stabil di harness — yang diuji
adalah semantik drain yang sama melalui kanal yang sama.

## Risks / Trade-offs

- **Drain tanpa batas waktu**: stream yang menggantung selamanya akan
  menahan proses; ini disengaja (supervisor adalah batas luar) dan
  dicatat sebagai trade-off, bukan disembunyikan.
- **Sinyal kedua**: diabaikan setelah yang pertama (default reactor
  tokio untuk ctrl_c); supervisor tetap dapat SIGKILL.

## Migration / Rollback

- Tidak ada perubahan config/API. Rollback: binary sebelumnya.

## Open Questions

Tidak ada.
