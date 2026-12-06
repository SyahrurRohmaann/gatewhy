# Proposal — Retry-After & Backoff Antar-Attempt

## Why

Dua perilaku retry hari ini melawan niat upstream dan memboroskan kuota:
(1) saat upstream membalas 429 dengan header `Retry-After`, gateway
mengabaikannya dan memakai tangga cooldown tetap 60→120→240→300 dtk —
key bisa dipakai lagi sebelum upstream mengizinkan (429 beruntun, risiko
throttle lebih keras) atau jauh sesudahnya; (2) antar-attempt dalam satu
request tidak ada jeda sama sekali — retry 5xx/timeout maupun rotasi
429/auth menembak upstream berikutnya seketika, memperburuk sikut-balik
dan membuat pola traffic kaku (thundering herd ke key berikutnya).
Roadmap Tahap 1 poin 1 menuntut keduanya.

## What Changes

- Cooldown 429 menghormati `Retry-After` dari upstream (delta-detik;
  format HTTP-date diabaikan secara aman) dengan aturan:
  `cooldown = max(tangga_backoff_level, retry_after_terparse)` dibatasi
  langit-langit konfigurasi baru `[upstream].max_cooldown_secs`
  (default 1800). Tangga backoff tetap naik per 429 beruntun.
- Antar-attempt diberi jeda: backoff eksponensial `base * 2^(attempt-1)`
  dengan jitter penuh (uniform `[0, cap]`), basis dari kunci config baru
  `[upstream].retry_backoff_base_ms` (default 100) dan langit-langit
  `[upstream].retry_backoff_max_ms` (default 2000). Jeda terjadi
  **sebelum attempt berikutnya**, tidak pernah setelah attempt terakhir,
  dan tidak pernah setelah byte stream pertama terkirim.
- Urutan jeda vs seleksi: attempt berikutnya tetap memilih key yang
  available setelah jeda (key hasil 429 sudah cooldown sehingga tidak
  terpilih ulang dalam jeda itu).

## Out of Scope

- Streaming hardening (heartbeat, cancel disconnect) — poin 2 tahap 1.
- Circuit breaker per deployment — Tahap 3.
- Menghormati `Retry-After` untuk status selain 429.

## Roadmap & ADR

- Tahap roadmap: Tahap 1 poin 1.
- ADR terdampak: tidak ada (memperkuat ADR-0003: snapshot-select/report
  tetap; hasil report kini membawa durasi cooldown hasil resolusi).

## Capabilities

### New Capabilities

- _(tidak ada)_

### Modified Capabilities

- `key-pool`: cooldown 429 = `max(tangga, Retry-After terparse)` dibatasi
  `max_cooldown_secs`; tangga tetap naik per 429 beruntun dan reset saat sukses.
- `config`: kunci baru `[upstream].max_cooldown_secs`,
  `retry_backoff_base_ms`, `retry_backoff_max_ms` dengan validasi terkait.
- `proxy-routing`: jeda backoff+jitter antar-attempt sesuai kunci config.

## Impact

- Kode: `gateway/src/config.rs`, `gateway/src/pool.rs`, `gateway/src/proxy.rs`,
  `gateway/tests/e2e.rs`.
- API: tidak ada perubahan permukaan API. Header `Retry-After` upstream
  pada respons error yang diteruskan tetap diteruskan apa adanya
  (perilaku passthrough yang sudah ada).
- Dependensi: tidak ada baru.
- Test: unit (parsing Retry-After delta-detik/format lain/tidak valid;
  resolusi cooldown max(tangga, retry_after) + cap; validasi kunci baru),
  e2e (429 dengan `Retry-After: 2` pada pool 1 key → request berikutnya
  tidak menembak key itu dalam < 2 dtk dan menerima error upstream asli;
  retry 5xx menembak upstream berikutnya setelah jeda terukur ≥ batas bawah).

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
