# Design — Rate Limiting Per Klien

## Context

Identitas klien kini tersedia di semua handler (`ChatProxy.identity`).
Usage per request selesai dicatat terpusat (`UsageLogCtx::record`).
Concurrency permit per deployment/key sudah ada di pool (ADR-0008) —
rate limit klien adalah lapisan ketiga yang berbeda pemiliknya
(identitas, bukan upstream).

## Decisions

### 1. Token bucket murni yang teruji, waktu terinjeksi

`TokenBucket { capacity, refill_per_sec, tokens: f64, last: Instant }`
dengan `try_take(n, now) -> Result<remaining, retry_after_secs>` dan
`refund` tidak ada (RPM sekali potong). Bucket TPM dipotong sebesar
`total_tokens` aktual sesudah record; bila usage tidak tersedia
(stream gagal), tidak dipotong (diterima: TPM adalah kontrol kasar).

Non-determinisme waktu dihindari dengan meneruskan `now: Instant`
dari pemanggil — unit test memakai instant buatan.

### 2. State di `SharedState`-level: `RateLimiter` di `AppConfig`?

Bucket per identitas harus bertahan lintas request tetapi reset wajar
saat reload mengubah limit: simpan di `AppConfig` sebagai
`DashMap<identity_name, Arc<Mutex<Buckets>>>` yang dibangun ulang
saat `new`, dipertahankan (tidak di-clear) saat `swap` kecuali nama
yang hilang dari config dibuang. Sederhananya: map di `PoolState`?
Tidak — rate limit adalah milik identitas klien, bukan pool upstream.
Tempat: struct baru di `AppConfig` (`rate_limits`) dibangun dari
snapshot config saat new/swap, dengan bucket per nama yang dibuat
malas (lazy) dari limit terkonfigurasi saat ini.

### 3. Urutan penegakan per request

auth → allowlist → RPM check&take → (setelah pemilih deployment)
concurrent permit klien selama attempt setup (permit pola ADR-0008,
stateless RAII di snapshot pemanggil) → attempts → TPM deduct pada
record usage. Penolakan RPM/concurrent: 429 + Retry-After + header
x-ratelimit-*; upstream tidak tersentuh.

### 4. Header pada respons sukses bila limit terkonfigurasi

`x-ratelimit-limit-requests`, `-remaining-requests`,
`-limit-tokens`, `-remaining-tokens` diisi dari snapshot bucket
identitas itu. Tanpa limit terkonfigurasi: tidak ada header tambahan.

## Risks / Trade-offs

- TPM direkam pasca-request: request raksasa pertama tetap lolos
  (estimasi context ADR-0008 adalah pagarnya) — dinyatakan.
- State in-memory hilang saat restart: diterima untuk Tahap 4 awal;
  store bersama adalah Tahap 6.

## Open Questions

Tidak ada.
