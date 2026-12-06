# Proposal — Strategi Seleksi Deployment

## Why

Fondasi deployment kini berjalan dengan urutan daftar murni. Tahap 3
menuntut strategi load balancing antar-deployment (roadmap: round-robin,
weighted sebagai generalisasi dari key, least-busy, lowest-latency,
priority) yang semuanya health-aware. Change ini mengganti pemilih
urutan-daftar dengan pemilih strategi per alias.

## What Changes

- Kunci config baru per alias: `[models.strategies] "alias" = "weighted"|"round_robin"|"priority"|"least_busy"|"lowest_latency"` (default `weighted`).
- Pemilih deployment (`select_deployment`):
  - `weighted` — weighted-random atas bobot deployment yang eligible;
  - `round_robin` — bergiliran antar-deployment eligible (counter atomik per alias);
  - `priority` — urutan daftar (fallback chain; perilaku fondasi saat ini);
  - `least_busy` / `lowest_latency` — **terdaftar dan valid**, berperilaku `weighted` sampai metrik in-flight/latency tersedia (Tahap 4). Dinyatakan eksplisit di docs dan log startup bila dipakai.
- Eligible = memiliki key available di pool-nya (memakai cooldown/retire yang ada). Bila tidak ada yang eligible, perilaku permukaan sama seperti sebelumnya.
- Urutan percobaan dalam satu request: deployment terpilih dulu; bila attempts-nya habis tanpa sukses, deployment eligible berikutnya dalam urutan strategi yang sama (fallback), sampai daftar habis.
- Counter round-robin per alias dipelihara di state proses (reset saat reload — diterima, sama seperti state pool).

## Out of Scope

- Metrik in-flight/latency nyata untuk least_busy/lowest_latency (Tahap 4 poin 4 metrics).
- Circuit breaker (change resiliensi berikutnya).

## Roadmap & ADR

- Tahap roadmap: Tahap 3, langkah 2 (seleksi).
- ADR: ADR-0007 poin 3.

## Capabilities

### Modified Capabilities

- `config`: kunci strategi per alias + validasi nilai yang dikenal.
- `key-pool`: semantik pemilihan deployment per strategi.

## Impact

- Kode: `gateway/src/config.rs`, `gateway/src/pool.rs` (counter RR bisa hidup di pool), `gateway/src/proxy.rs` (loop luar memakai pemilih strategi).
- API: tidak ada perubahan permukaan; perilaku default (weighted) untuk
  satu deployment implisit identik dengan sebelumnya.
- Test: unit (pemilih deterministik untuk RR/priority; distribusi weighted), e2e (RR menyebar hit ke dua upstream; priority tetap urutan; weighted pada dua deployment teramati menyebar).

## Verification

- [ ] `cargo test` hijau
- [ ] `cargo clippy -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
