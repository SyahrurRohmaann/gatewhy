# Design — Strategi Seleksi Deployment

## Context

Loop luar fondasi berjalan dalam urutan daftar. Yang dibutuhkan:
strategi per alias yang memilih urutan percobaan deployment yang
eligible, dengan fallback ke deployment berikutnya bila attempts
deployment pertama habis.

## Goals / Non-Goals

**Goals:**
- Weighted/round-robin/priority berperilaku benar dan teruji.
- Default (weighted, satu deployment) identik dengan perilaku lama.

**Non-Goals:**
- Metrik nyata untuk least_busy/lowest_latency (dinyatakan weighted).

## Decisions

### 1. Pemilih murni yang dapat diuji: `order_for_attempts`

Fungsi murni `(strategy, eligible: &[(index, weight)], rng, rr_counter) -> Vec<usize>`
mengembalikan urutan indeks deployment untuk dicoba:
- priority: urutan daftar apa adanya;
- weighted: undian tanpa pengembalian (sample sequential weighted tanpa penggantian): pilih satu, singkirkan, ulangi;
- round_robin: mulai dari `counter % len`, lalu berputar;
- least_busy/lowest_latency: sama dengan weighted (dinyatakan).

Urutan hasil dipakai loop luar sebagai ganti urutan daftar.

### 2. Counter RR di `PoolState` (atomik per alias)

`DashMap<String alias, AtomicU64>` di pool; naik setiap pemilihan
RR. Reset otomatis saat rebuild (reload) — diterima.

### 3. Eligible ditentukan pool

Deployment eligible bila `pool.has_available(dep_pool_id)`. Strategi
hanya mengurutkan yang eligible; bila tidak ada yang eligible,
permukaan error lama berlaku (last_fail bila ada, else 503/401).

### 4. Validasi strategi dikenal

Nilai tak dikenal ditolak validasi (daftar enum eksplisit) —
kesalahan ketik operator tidak boleh diam-diam menjadi weighted.

## Risks / Trade-offs

- Urutan weighted acak per request membuat distribusi tidak deterministik
  untuk pengujian e2e — mitigasi: uji unit dengan RNG seeded untuk
  pemilih murni; e2e hanya menguji properti (keduanya terpilih ≥1 kali
  dalam N request) dengan toleransi longgar.
- least_busy/lowest_latency sebagai weighted: dinyatakan di docs/ADR,
  bukan perilaku diam-diam.
