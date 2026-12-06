# Design — Resiliensi Deployment

## Context

`run_attempts` memilih deployment eligible via `pool.has_available`.
Outcome per attempt sudah dilaporkan ke pool (`report_in`). Yang belum
ada: agregasi kegagalan per deployment menjadi keputusan "jangan coba
deployment ini dulu".

## Goals / Non-Goals

**Goals:**
- Deployment yang gagal beruntun dilewati cepat tanpa membakar
  attempts request berikutnya.
- Timeout per-deployment teramati perilakunya.

**Non-Goals:**
- TTFT/idle stream deadlines (dinyatakan).

## Decisions

### 1. State breaker di `PoolState`, dicatat pada `report_in`

Per deployment: `{ consecutive_failures: u32, open_until: Option<Instant> }`.
- `Outcome::Success` → failures = 0, sirkuit tertutup.
- `RateLimited`/`AuthFailed`/`Retryable`-transport → failures += 1;
  mencapai threshold → `open_until = now + open_secs`.
- `FailFast` di proxy dilaporkan sebagai Success (key tidak dihukum) —
  konsisten: 400 bukan kesalahan deployment.
- `has_available(dep)` kini juga mensyaratkan sirkuit tertutup
  (`open_until` lewat atau tidak ada).
- Half-open: setelah `open_until` lewat, deployment eligible lagi;
  hasil request berikutnya menentukan (sukses → tutup; gagal →
  failures sudah ≥ threshold sehingga membuka lagi seketika dengan
  jendela baru).

`probe()` yang sudah ada tidak diubah: ia hanya mereset key yang
jendelanya lewat; breaker memakai waktu yang sama.

### 2. Konfigurasi per deployment dengan default

```toml
{ name = "p1", ..., circuit = { failure_threshold = 5, open_secs = 30 },
  request_timeout_secs = 60 }
```
`circuit` opsional (default 5/30). `failure_threshold == 0` atau
`open_secs == 0` ditolak validasi. Timeout deployment 0 ditolak.

### 3. Timeout per-request, bukan per-client

`forward` menerima timeout efektif deployment dan menyetel
`.timeout(...)` pada RequestBuilder. Ini menghindari rebuild client
per deployment (yang akan merusak pool koneksi bersama) sambil tetap
memberi override yang teramati.

## Risks / Trade-offs

- Threshold rendah + open_secs panjang dapat mengunci deployment yang
  sehat kembali terlalu lama; default 5/30 konservatif dan dapat
  diubah per deployment.
- `Retryable` dari transport memengaruhi breaker; 429 juga — keduanya
  adalah sinyal ketidaksehatan deployment yang sah.

## Open Questions

Tidak ada.
