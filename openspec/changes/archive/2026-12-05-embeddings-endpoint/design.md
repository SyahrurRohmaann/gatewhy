# Design — POST /v1/embeddings

## Context

`chat_completions` menduplikasi pola yang dibutuhkan semua endpoint
Tahap 2: auth → snapshot config → baca body berbatas → parse JSON →
validasi khas → resolve alias → (chat saja: injeksi) → loop attempt.
Perbedaan embeddings hanya pada validasi (`input`, bukan `messages`)
dan absennya injeksi/streaming.

## Goals / Non-Goals

**Goals:**
- Satu jalur bersama untuk passthrough endpoint baru, tanpa menggandakan
  loop retry (≈180 baris) per endpoint.
- Perilaku chat tidak berubah sama sekali.

**Non-Goals:**
- Generalisasi berlebihan: handler chat tetap jalur khususnya.

## Decisions

### 1. Ekstrak loop attempt menjadi metode bersama

`run_attempts(upstream_body, is_stream, client_alias, snapshot) -> Response`
dipakai chat (setelah injeksi) dan passthrough endpoint. Kandungan loop
tidak berubah; ini refactor murni yang dibuktikan test lama tetap hijau.

### 2. Handler passthrough parameterized validasi

`proxy_passthrough(req, kind)` dengan kind menentukan path upstream dan
validator kecil:
- embeddings: `input` ada (string/array), model wajib resolve, stream=false.

Validasi passthrough mengembalikan error envelope yang sama
(`missing_input`/param `"input"`).

### 3. `forward` menerima path

`ForwardCtx` mendapat field `path: &'static str` (mis. `"chat/completions"`
vs `"embeddings"`); URL dibangun dari path itu. Relay JSON/SSE tidak
berubah (model rewrite bekerja untuk semua respons JSON yang punya
field `model`).

## Risks / Trade-offs

- Refactor loop menyentuh jalur chat yang teruji — mitigasi: seluruh
  suite lama harus tetap hijau tanpa perubahan assertion.
- Upstream OpenAI-compatible yang tidak mendukung embeddings membalas
  404 — diteruskan apa adanya (fail-fast), perilaku yang benar.

## Migration / Rollback

- Route baru bersifat aditif. Rollback: binary sebelumnya (404 pada path baru).

## Open Questions

Tidak ada.
