# Proposal — Policy Per-Model Per-Apikey (Steps, Concurrency, Context)

## Why

Fondasi deployment (ADR-0007) memberi identitas per deployment dan per
key, tetapi belum ada knob operasional per identitas itu. Operator
meminta fleksibilitas mengatur, dari setiap model/apikey tertentu:
jumlah step (attempts), concurrency (request serentak), dan batas
context window. ADR-0008 mengunci keputusan ini; change ini
mengimplementasikannya.

## What Changes

- **Steps**: `max_attempts` opsional per deployment (total attempt
  dalam deployment itu per request klien; default `1 + max_retries`
  global). Minimum 1; 0 ditolak validasi.
- **Concurrency**:
  - `max_concurrency` opsional per deployment: semaphore in-flight;
    penuh → deployment tidak eligible (fallback normal berjalan).
  - `max_concurrency` opsional per entri key: semaphore in-flight per
    (deployment, key); penuh → key itu tidak terpilih.
  - Absen = tak terbatas (perilaku lama persis).
- **Context**: `max_context_tokens` opsional per deployment: estimasi
  token request = ceil(chars JSON/4); melewati batas → 413
  `context_too_large` sebelum upstream. Estimasi kasar dinyatakan.

## Out of Scope

- Estimasi token presisi/tokenizer per model (Tahap 4 bersama usage).
- Antrean/waiting saat concurrency penuh (sengaja tidak eligible).

## Roadmap & ADR

- Tahap roadmap: pelengkap Tahap 3 (pasca-ADR-0008), prasyarat fleksibilitas Tahap 4.
- ADR: ADR-0008 (baru).

## Impact

- Kode: `config.rs`, `pool.rs`, `proxy.rs`, test unit+e2e.
- API: error baru hanya `413 context_too_large` pada konfigurasi yang disetel eksplisit; default tidak berubah.
- Test: unit (validasi, estimasi, permit semaphore), e2e (steps override, concurrency penuh → fallback, context besar ditolak).
