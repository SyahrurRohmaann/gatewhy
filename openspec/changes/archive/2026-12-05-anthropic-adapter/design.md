# Design — Adapter Anthropic (Non-Streaming)

## Context

`forward` saat ini mengasumsikan dialek OpenAI untuk semua deployment.
Adapter diintegrasikan di dua titik: pembangunan request (URL/header/body)
dan relay respons non-streaming.

## Decisions

### 1. Trait `Provider` dengan tiga operasi murni

```rust
pub trait Provider {
    fn build_request(&self, dep: &ResolvedDeployment, body: &Value, key: &SecretString)
        -> (String, Vec<(String,String)>, Value);
    fn translate_response(&self, body: &Value, alias: &str) -> Value; // Messages -> OpenAI shape
}
```

OpenAI-passthrough adalah implementasi default (perilaku lama persis):
URL `{base}/v1/chat/completions`, header Bearer, body apa adanya.

### 2. Translasi request OpenAI → Messages (subset yang jujur)

- `model` → `dep.upstream_model`
- `messages`: role `system` diekstrak ke field `system` (string gabungan
  dengan newline bila beberapa); role lain apa adanya
  (`user`/`assistant` dengan content string atau array parts teks saja;
  parts non-teks (image/tool) **dinyatakan tidak didukung** change ini —
  diteruskan sebagai teks placeholder? Tidak: adapter menolak dengan
  error terstruktur `unsupported_content` agar tidak diam-diam rusak.)
- `max_tokens`: wajib di Messages — dari `max_completion_tokens` client,
  else `max_tokens`, else default 1024 (dinyatakan).
- `temperature`/`top_p`/`stop` diteruskan bila ada.
- Field lain yang tak terpetakan (tools, response_format, dll.)
  **dinyatakan tidak diteruskan** di change ini (bukan dibuang diam-diam:
  terdaftar di design + docs provider).

### 3. Translasi respons Messages → OpenAI

`content[]` teks digabung menjadi `choices[0].message.content`;
`stop_reason` dipetakan (`end_turn→stop`, `max_tokens→length`,
`tool_use→tool_calls` — tool_use dinyatakan di luar cakupan 5a bila
muncul: teksnya tetap diambil, tanpa struktur tool_calls);
`usage.input_tokens/output_tokens` → prompt/completion/total.
Field lain (`id`, `type: message`) diteruskan bila tidak konflik.

### 4. Streaming ditolak eksplisit

`stream: true` ke deployment anthropic → 400 `streaming_not_supported`
sebelum upstream. (5b mengangkat batasan ini.)

### 5. Native /v1/messages

Handler tipis: auth gateway → body limit → model dari body (bila ada)
diresolve sebagai alias ke deployment anthropic; tanpa model →
deployment anthropic pertama dari alias `default` tidak ada… agar
sederhana dan jujur: model **wajib** dan adalah alias gateway.
Respons/envelope error gateway sama; body diteruskan verbatim ke
adapter `build_request_native` (tanpa translasi). Ini perubahan 5a;
translasi event streaming native menyusul 5b bersama jalur OpenAI-nya.

## Risks / Trade-offs

- Subset Messages tanpa tools/images ditolak dengan error eksplisit —
  lebih baik daripada translasi yang salah diam-diam.
- `max_tokens` default 1024 dapat memotong respons panjang; operator
  dapat menyetelnya per deployment kelak (knob `default_max_tokens`
  dinyatakan sebagai batas bila dibutuhkan).
