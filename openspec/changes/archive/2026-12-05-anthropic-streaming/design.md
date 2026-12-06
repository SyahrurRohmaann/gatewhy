# Design — Streaming Anthropic

## Context

`rewrite_sse` saat ini: carry per baris, rewrite `model`, ekstraksi
usage, heartbeat saat diam, event error terminal saat upstream error.
Translator Anthropic harus hidup di dalamnya tanpa mengubah
invariant-invariannya (docs/08 aturan streaming).

## Decisions

### 1. Translator sebagai fungsi murni ber-state kecil

`StreamTranslator` struct di adapter: `{ message_id, model_seen,
input_tokens }`. Metode `translate(event: &Value) -> Option<Value>`
mengembalikan chunk OpenAI (belum ber-field `data:`) atau `None`
untuk dilewati. State hanya untuk id + usage awal.

### 2. Integrasi di `rewrite_sse` lewat enum mode

Parameter baru `mode: SseMode::{Passthrough, Anthropic(Box<StreamTranslator)>}`:
- Passthrough: perilaku lama persis.
- Anthropic: setiap payload JSON diterjemahkan; hasil `Some` →
  serialisasi ulang sebagai baris `data:`; `None` → baris dilemparkan
  (tidak di-yield); payload tak terparse → diteruskan verbatim.
  Usage tetap diekstrak dari event terjemahan maupun asli
  (`extract_usage` membaca kedua bentuk: chunk hasil terjemahan
  membawa `usage` ala OpenAI di event penutup — extractor yang ada
  membacanya).

Heartbeat/ping upstream dan timeout heartbeat gateway tidak berubah:
ping keluar saat upstream diam melewati interval, sebelum maupun
sesudah translator.

### 3. `message_delta` adalah satu-satunya pembawa finish+usage

Chunk penutup dibangun dari `delta.stop_reason` + usage gabungan
(input dari message_start bila belum ada di message_delta).
`message_stop` setelahnya menghasilkan hanya `[DONE]`.

### 4. Native tetap verbatim

Klien Messages native menerima event Messages apa adanya — termasuk
thinking — kecuali batasan 5a untuk native stream yang sebelumnya
ditolak: penolakan `stream:true` pada native **diangkat** di 5b karena
verbatim relay sudah benar untuk native. (Permukaan OpenAI tetap
tanpa thinking.)

## Risks / Trade-offs

- Event bentuk tak terduga dilewati diam-diam: dinyatakan; golden
  tests mengunci event-event yang didukung.
- Chunk OpenAI awal (message_start) tanpa delta.content dapat
  membingungkan parser klien yang ketat — bentuk yang sama dengan
  yang dihasilkan upstream OpenAI-compatible asli (chunk pertama
  ber-delta kosong), diterima.

## Open Questions

Tidak ada.
