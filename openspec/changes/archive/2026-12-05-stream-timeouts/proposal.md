# Proposal — Timeout TTFT & Idle Stream (Tahap 6c)

## Why

Sejak Tahap 3 dicatat sebagai batas yang dinyatakan: tidak ada
timeout level-stream. Relay hanya mengenal heartbeat (komentar
`: ping` saat upstream diam melewati `stream_heartbeat_secs`) —
stream yang menggantung selamanya (upstream hidup tapi tidak
pernah mengirim byte pertama, atau berhenti di tengah tanpa
menutup) akan menggantung selamanya pula di sisi klien, dan
attempt guard (6b) tetap terangkat sampai klien menyerah.

## What Changes

- Dua knob baru di `[upstream]`, keduanya **default 0 = mati**
  (perilaku lama persis — dinyatakan di config validation agar
  tidak ada perubahan perilaku senyap):
  - `stream_ttft_timeout_secs` — batas waktu dari relay mulai
    sampai **byte upstream pertama** diterima. Melewati batas →
    stream diakhiri dengan event error terminal terstruktur
    yang sudah ada (`upstream stream interrupted`), tanpa
    `[DONE]`, tanpa pencatatan usage (konsisten dengan error
    transport mid-stream).
  - `stream_idle_timeout_secs` — batas jeda maksimum antar byte
    upstream setelah byte pertama. Melewati batas → akhir yang
    sama persis.
- Interaksi dengan heartbeat: heartbeat tetap diinjeksikan tiap
  interval diam di bawah ambang timeout yang aktif — klien tetap
  terjaga selama timeout belum terlampaui; timeout menang saat
  terlampaui. Bila timeout yang relevan adalah yang terkecil,
  ia yang memandu deadline tunggu berikutnya.
- Konfigurasi per deployment? — **Keputusan**: global di
  `[upstream]` saja di 6c (konsisten dengan heartbeat yang juga
  global). Override per-deployment menyusul bila kebutuhan nyata.

## Out of Scope

- Timeout total stream (durasi keseluruhan) — request timeout
  reqwest per-attempt yang ada tetap domainnya; TTFT/idle adalah
  yang diminta batas Tahap 3.
- Retry ke deployment lain setelah byte pertama terkirim —
  kontrak lama: error mid-stream adalah terminal untuk request
  itu (tidak pernah ada retry setelah chunk pertama).

## Roadmap & ADR

- Tahap roadmap: Tahap 6 langkah c (mengangkat batas Tahap 3).
- ADR: tidak ada ADR baru (perluasan config + relay yang sudah ada).

## Capabilities

### Modified Capabilities

- `proxy-routing`: relay stream mengenal deadline TTFT/idle.

## Impact

- Kode: `config.rs` (dua field + default 0 + validasi: nilai
  non-nol ≥ 1 selalu valid; keduanya opsional), `proxy.rs`
  (`rewrite_sse` menerima `StreamTimeouts`, deadline dinamis per
  tunggu), docs.
- Test: unit config defaults; e2e: TTFT mati (upstream diam sebelum
  byte pertama → error terminal dalam batas waktu), idle mati
  (chunk lalu diam → error terminal, chunk pertama tetap sampai),
  heartbeat tetap bekerja saat timeout mati/di atas interval
  (regresi perilaku lama), stream normal tidak berubah.

## Verification

- [x] `cargo test` hijau
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
