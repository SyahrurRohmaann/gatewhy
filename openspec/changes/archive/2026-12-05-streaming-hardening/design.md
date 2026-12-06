# Design — Streaming Hardening

## Context

`rewrite_sse` adalah `async_stream` yang me-yield per baris; `relay_stream`
membungkusnya menjadi `Body::from_stream`. Error upstream menjadi item
`Err(io::Error)`. Tidak ada timer, tidak ada header anti-buffering, dan
perilaku cancel bergantung pada drop implisit oleh hyper.

## Goals / Non-Goals

**Goals:**
- Koneksi streaming tetap hidup melewati idle-timeout perantara.
- Perilaku putus/error dapat diamati klien secara terstruktur.
- Cancel saat disconnect deterministik **dan teruji**.

**Non-Goals:**
- Heartbeat sebagai event `data:` — akan mengotori parser JSON klien.
  Komentar SSE (`: ...`) adalah mekanisme standar dan diabaikan parser.
- Menambah event setelah `[DONE]` normal.

## Decisions

### 1. Heartbeat di dalam `rewrite_sse` via `tokio::select!`

Loop membaca chunk upstream dengan `next()` yang dibungkus dalam
`tokio::time::timeout(idle, stream.next())`:
- chunk tiba → proses seperti sekarang, reset timer;
- timeout → yield `: ping\n\n`, loop (timer reset);
- stream berakhir (`None`) → flush carry tersisa seperti sekarang, selesai.

Interval dari `[upstream].stream_heartbeat_secs` diteruskan ke
`rewrite_sse` sebagai parameter (fungsi tetap murni terhadap stream;
config dibaca pemanggil dari snapshot aktif, konsisten dengan
`max_cooldown` di change sebelumnya).

Alternatif ditolak:
- *Task terpisah yang menyuntik ke channel*: menambah kanal dan urutan
  race antara chunk nyata dan ping; select dalam loop yang sama menjaga
  urutan tunggal yang sudah ada.
- *`setInterval`-style ticker paralel*: sama, plus ping bisa terkirim
  tepat setelah `[DONE]`.

### 2. Error mid-stream menjadi event data terakhir, bukan item Err

Pada `Err(e)` dari upstream: log `warn!` (nama key sudah tidak tersedia
di level ini — pesan generik tanpa secret), yield
`data: {"error":...}\n\n`, lalu break. Ini membuat klien yang membaca
JSON per-event melihat error yang dapat diparse, dan klien yang membaca
mentah melihat penutup yang jelas. `[DONE]` **tidak** dikirim karena
respons tidak selesai secara normal — SDK yang jujur harus melihat
kegagalan, bukan kesuksesan palsu.

Alternatif ditolak: meneruskan `Err(io::Error)` seperti sekarang —
hyper menutup koneksi tanpa body; SDK memperlakukannya sebagai kegagalan
transport tanpa pesan.

### 3. Cancel deterministik = drop yang teramati, dibuktikan test

Pola pull `async_stream` + `Body::from_stream` sudah membatalkan
future upstream saat body di-drop. Yang kurang adalah **jaminan yang
teruji**: e2e disconnect memakai upstream yang mencatat kapan handler-nya
dibatalkan (stream yang menunggu dan mengamati drop), klien gateway
membaca satu chunk lalu menjatuhkan koneksi, dan test menegaskan
handler upstream selesai (dibatalkan) dalam batas waktu singkat.
Implementasi menjaga struktur ini secara eksplisit: tidak ada task
lepas yang memegang stream di luar body respons.

### 4. `X-Accel-Buffering: no` di `relay_stream`

Ditambahkan bersama `content-type` pada respons streaming saja
(respons JSON biasa tidak membutuhkannya).

## Risks / Trade-offs

- **Ping pada klien yang tidak menyukai komentar**: parser SSE standar
  (termasuk SDK OpenAI resmi) mengabaikan baris `:`; risiko diterima
  dan merupakan praktik umum (mis. Anthropic/OpenAI streaming di
  belakang proxy).
- **Interval terlalu agresif**: default 15 dtk konservatif; operator
  dapat menaikkan. Validasi `>= 1` mencegah busy-loop.
- **E2E waktu-nyata**: heartbeat diuji dengan interval 1 dtk dan
  upstream yang menunda chunk pertama ~1.2 dtk; toleransi longgar
  (ping muncul sebelum chunk pertama tiba) agar tidak flaky di CI lambat.

## Migration / Rollback

- Kunci config baru punya default; config lama tetap valid. Rollback:
  binary sebelumnya mengabaikan kunci baru.

## Open Questions

Tidak ada.
