# Proposal — Streaming Anthropic (Tahap 5b)

## Why

Change 5a menolak `stream: true` ke deployment Anthropic secara
eksplisit. Batasan itu kini diangkat: event Messages diterjemahkan
menjadi chunk OpenAI di dalam relay SSE yang sudah ada (carry antar
chunk, heartbeat, event error terminal tidak berubah).

## What Changes

- Adapter Anthropic menyatakan `supports_streaming() = true`;
  request streaming diterjemahkan: `stream: true` disetel pada body
  Messages, URL `/v1/messages` sama seperti non-streaming.
- Translator event murni `translate_stream_event(event_json, state)`
  di `provider/anthropic.rs`:
  - `message_start` → chunk pertama (id dari message, model alias,
    `choices[0].delta = {}` kosong);
  - `content_block_delta` dengan `delta.type = text_delta` →
    chunk delta dengan potongan teks itu;
  - `content_block_delta` dengan `thinking_delta` → dilewati tanpa
    chunk (extended thinking dinyatakan tidak diteruskan di 5b);
  - `message_delta` → chunk penutup dengan `finish_reason` terpetakan
    dan `usage` (input dari message_start, output terbaru);
  - `message_stop` → `[DONE]`;
  - event tak dikenal → dilewati tanpa chunk (ping/pong aman).
- `rewrite_sse` menerima mode translator opsional: untuk deployment
  Anthropic (non-native), setiap baris `data:` JSON diterjemahkan
  lewat fungsi murni itu; baris tak terparse diteruskan apa adanya
  seperti sebelumnya. Native `/v1/messages` tetap verbatim.
- Golden streaming: urutan event → urutan chunk yang diharapkan.

## Out of Scope

- Thinking blocks sebagai konten (dinyatakan dibuang di 5b).
- Tool-use streaming (dinyatakan menyusul bersama tools di adapter).

## Roadmap & ADR

- Tahap roadmap: Tahap 5 langkah b.
- ADR: ADR-0009 (tidak berubah).

## Capabilities

### Modified Capabilities

- `proxy-routing`: streaming ke deployment Anthropic dilayani lewat translasi event.

## Impact

- Kode: `provider/anthropic.rs`, `provider/mod.rs` (API translasi event opsional pada trait), `proxy.rs` (rewrite_sse mode translator).
- Test: golden streaming + e2e SSE Anthropic → chunk OpenAI.

## Verification

- [x] `cargo test` hijau (termasuk golden stream)
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
