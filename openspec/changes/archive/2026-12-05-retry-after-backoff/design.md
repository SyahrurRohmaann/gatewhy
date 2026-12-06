# Design — Retry-After & Backoff Antar-Attempt

## Context

`pool.report(hash, Outcome::RateLimited)` memakai `COOLDOWN_STEPS`
[60, 120, 240, 300] berdasarkan `backoff_level`. `forward` membuang semua
header 429 setelah meneruskan body error ke `last_fail`. Loop retry di
`chat_completions` langsung lanjut ke attempt berikutnya tanpa jeda —
baik untuk rotasi 429/auth maupun retry 5xx/timeout.

## Goals / Non-Goals

**Goals:**
- Cooldown tidak pernah lebih pendek dari yang diminta upstream lewat
  `Retry-After` (delta-detik), dan tidak pernah lebih panjang dari
  langit-langit operator.
- Jeda antar-attempt terukur, berjitter, terkonfigurasi, dan tidak
  pernah menunda respons akhir.

**Non-Goals:**
- Parsing HTTP-date pada `Retry-After`: format ini jarang dipakai API
  LLM dan rawan salah tafsir zona waktu; nilai yang tidak terparse
  sebagai delta-detik diperlakukan sebagai tidak ada header. parser
  tetap murni dan dapat diuji tabel.
- Menunggu cooldown key yang sama di dalam satu request (request tetap
  gagal-cepat ke error upstream terakhir bila attempts habis / tidak ada
  key available) — semantik permukaan-error yang sudah ada tidak diubah.

## Decisions

### 1. `Outcome::RateLimited { retry_after: Option<Duration> }` membawa resolusi ke pool

`forward` mem-parse header sebelum mengonsumsi response, meneruskan
`Option<Duration>` lewat `ForwardResult::RateLimited`. `pool.report`
menghitung `durasi = min(max(tangga[level], retry_after.unwrap_or(0)), max_cooldown)`.
`max_cooldown` diteruskan ke `report` sebagai parameter (pool tidak
memegang config; pemanggil membaca kunci dari snapshot config aktif
seperti `max_retries`).

Alternatif ditolak:
- *Pool membaca config sendiri*: pool saat ini tidak bergantung pada
  `Config` setelah konstruksi kecuali `rebuild`; memegang config aktif
  akan menambah coupling dan pertanyaan soal reload.
- *Proxy menghitung cooldown penuh lalu menyuruh pool menerimanya*:
  memecah pemilik tangga backoff; level tetap milik pool.

### 2. Parser `Retry-After` hanya menerima delta-detik

`parse_retry_after(&HeaderMap) -> Option<Duration>`: ambil header pertama,
trim, parse `u64`; disjoins — kosong/tidak numerik/format tanggal →
`None`. Nilai raksasa dijepit oleh langit-langit di pool, bukan parser.

### 3. Jeda antar-attempt di loop, bukan di `forward`

Setelah outcome bukan sukses dan attempts masih tersisa, loop menghitung
`cap = min(max_ms, base_ms * 2^(attempts_done-1))` lalu tidur
`uniform(0..=cap)` ms dari RNG per-request yang sudah ada (seeded per
request; distribusi tidak butuh ketidakterdugaan kriptografis — tujuannya
menyebar pola retry antar-klien). Jeda **tidak** terjadi setelah attempt
terakhir dan tidak setelah `Success`/`FailFast` (langsung return).

Alternatif ditolak:
- *Jitter deterministik dari jam*: sama saja flaky di test; RNG yang ada
  cukup.
- *Sleep hanya untuk 5xx*: rotasi 429 seketika ke key lain saat upstream
  sedang menekan adalah pola yang justru ingin dihindari poin ini.

### 4. Kunci config baru di `[upstream]` dengan default konservatif

- `max_cooldown_secs` default 1800 (30 mnt — tidak pernah lebih pendek
  dari retire auth; cukup untuk `Retry-After` harian yang wajar).
- `retry_backoff_base_ms` default 100, `retry_backoff_max_ms` default 2000.
- Validasi: semua > 0 pola yang masuk akal — `max_cooldown_secs >= 1`,
  `base_ms >= 1`, `max_ms >= base_ms`. Reload ditolak bila dilanggar
  (pola validate-before-swap yang sudah ada).

## Risks / Trade-offs

- **Latensi tambahan pada jalur gagal**: request yang gagal total kini
  bisa tertunda sampai jumlah attempt × cap (default: ≤ ~3×2 dtk).
  Diterima: ini harga dari tidak memperburuk throttle upstream; langit-
  langitnya konfigurasi.
- **Test waktu nyata**: e2e jeda memakai batas bawah terukur (sleep
  `uniform(0..cap)` bisa saja 0) — skenario dipilih agar deterministik:
  verifikasi cooldown `Retry-After` memakai status "request kedua
  ditolak tanpa menyentuh upstream", bukan pengukuran durasi; verifikasi
  jeda memakai cap yang cukup besar dan memeriksa *urutan* event di fake
  upstream dengan toleransi, bukan nilai jitter persis.

## Migration / Rollback

- Config lama tetap valid (semua kunci baru punya default). Rollback:
  binary sebelumnya mengabaikan kunci baru.

## Open Questions

Tidak ada.
