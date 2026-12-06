# Design — Strategi Metrik Nyata

## Context

Ordering deployment terjadi sekali di awal request
(`run_attempts`): eligible → `order_deployments` → fallback loop.
Metrik dibaca pada momen ordering itu. In-flight harus mencerminkan
attempt yang sedang berjalan *saat itu*, dan latensi harus
mencerminkan attempt yang *selesai sebelumnya*.

## Decisions

### 1. Guard RAII memegang kedua sinyal

```rust
pub struct AttemptGuard { pool: Weak<PoolState>?, dep_id: String, started: Instant, finished: bool }
```

- `PoolState` dimiliki `Arc` di `AppConfig` — guard memegang
  `Arc<PoolState>` clone (murah) + dep_id. Clone Arc per attempt
  dapat diterima (sudah pola yang sama di tempat lain).
- `begin_attempt` menaikkan `in_flight` (fetch_add) dan mencatat
  `started = Instant::now()`.
- `finish(self)` — idempoten via flag: menurunkan in-flight,
  mendorong sampel latensi ke EMA.
- `Drop` tanpa `finish`: menurunkan in-flight saja (tanpa sampel).
  Ini menutup semua jalur keluar (return dini, panic unwind,
  disconnect saat stream dibuang).
- EMA: sampel pertama = nilai itu; berikutnya
  `ema = ema + (sample - ema) / 8` (alpha = 1/8, aritmetika
  integer µs, saturating). Disimpan `AtomicU64` µs + flag ada-sampel
  terpisah (`AtomicBool` per deployment di map yang sama:
  `latency: DashMap<String, (AtomicU64, AtomicBool)>` — atau
  simpan `u64::MAX` sebagai "belum ada sampel". Dipilih:
  `AtomicU64` dengan sentinel `u64::MAX` = belum ada sampel;
  `deployment_metrics` menerjemahkannya ke `None`).

### 2. Siklus hidup guard di proxy

- Non-stream: guard dibuat tepat setelah `select_in` sukses;
  `finish()` dipanggil setelah outcome diketahui, di titik yang
  sama dengan `report_in` saat ini (Success/RateLimited/
  AuthFailed/Retryable/FailFast — kelimanya mencatat sampel;
  untuk FailFast yang dilaporkan sebagai Success ke breaker,
  guard juga `finish`).
- Stream: attempt belum "selesai" saat header diterima — guard
  harus hidup sampai relay stream berakhir. `forward` untuk
  stream mengembalikan `Response` dengan body hasil `relay_stream`;
  guard dipindahkan ke dalam closure `on_usage`-sejenis: relay
  stream menerima guard dan memanggil `finish()` dari dalam
  stream wrapper tepat sebelum stream berakhir normal, dan
  `Drop` menutup jalur error/disconnect. Implementasi konkret:
  `relay_stream` menerima `Option<AttemptGuard>`; sukses header
  sudah dilaporkan ke breaker di titik outcome saat ini juga
  (perilaku lama tidak berubah) — **tapi** guard.finish() untuk
  stream dipanggil oleh wrapper stream (di `rewrite_sse` on_usage
  analog: titik yang sama persis dengan pencatatan usage, yaitu
  akhir normal). Di akhir abnormal (error/disconnect): drop tanpa
  finish → in-flight turun, tanpa sampel latensi.
  Konsekuensi yang dinyatakan: latensi stream = total durasi
  stream (bukan TTFT) — untuk attempt berikutnya ordering membaca
  durasi total. Jujur untuk tujuannya (deployment yang
  menyelesaikan stream lebih cepat), dan TTFT adalah domain 6c.

  Catatan implementasi: pencatatan outcome breaker untuk stream
  tetap terjadi saat header diterima (perilaku RunAttempts yang
  ada tidak berubah); yang berubah hanya *kapan* guard selesai.

### 3. Ordering memakai snapshot metrik

Di titik ordering, proxy membaca `(in_flight, latency)` untuk
setiap deployment eligible (per pool_id efektif: global-pool
deployment memakai id implisit — metriknya berbagi dengan semua
alias legacy, dinyatakan). Snapshot dibaca sekali; ordering tidak
berubah di tengah request.

### 4. Stabilitas & ties

`least_busy`: `(in_flight asc, index asc)` — stabil, deterministik.
`lowest_latency`: `(latency_us.unwrap_or(0) asc, index asc)` —
deployment tanpa sampel menang (0) sehingga deployment baru
mendapat sampel sebelum strategi benar-benar memilih berdasarkan
data (eksplorasi alami, dinyatakan).

### 5. Overflow & rebuild

- µs disimpan `u64` (saturating pada konversi Duration).
- `rebuild()` membersihkan map metrik (konsisten dengan breaker).
- Counter in-flight memakai `AtomicU64` Relaxed — ordering tidak
  butuh presisi sinkronisasi, hanya aproksimasi yang jujur.

## Risks / Trade-offs

- Guard yang tertinggal oleh bug jalur (semua return) akan
  menggembungkan in-flight — dimitigasi RAII Drop; teruji unit.
- EMA alpha 1/8 berarti ~beberapa sampel untuk adaptasi; dapat
  diterima untuk ordering heuristik, bukan kontrol presisi.
- Metrik per pool_id: deployment berbagi pool global berbagi
  metrik — dinyatakan di docs.
