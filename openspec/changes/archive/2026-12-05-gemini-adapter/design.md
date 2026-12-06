# Design — Adapter Gemini

## Context

Gemini adalah adapter pertama yang butuh *stream translator kedua*
dengan bentuk state berbeda (tanpa message_start; usage hanya di
event terakhir). Relay 5b sudah punya `SseMode::Anthropic(Box<…>)`
yang terikat tipe Anthropic. 5d menggeneralkannya.

## Decisions

### 1. Trait stream translator di `provider/mod.rs`

```rust
pub trait StreamTranslatorTrait: Send {
    /// One upstream event -> one OpenAI chunk JSON, the sentinel
    /// `Value::Null` for stream end (`[DONE]`), or None to drop.
    fn translate(&mut self, event: &Value) -> Option<Value>;
}
```

- `Provider::stream_translator(&self) -> Option<Box<dyn StreamTranslatorTrait>>`
  default `None`.
- AnthropicProvider mengimplementasikannya (bungkus `StreamTranslator`
  5b) — perilaku identik, jalur kode satu.
- GeminiProvider mengembalikan translator Gemini-nya.
- `proxy.rs`: `SseMode::Translated(Box<dyn StreamTranslatorTrait>)`
  menggantikan varian Anthropic lama; pemilihan mode: native →
  Verbatim; selain itu `provider.stream_translator()` bila ada
  (Anthropic/Gemini), else Passthrough.

### 2. Request translation (subset jujur)

Sama ketatnya dengan Anthropic 5a: text-only; part non-text →
`TranslateError::UnsupportedContent` → sentinel body →
400 `unsupported_content` sebelum upstream. `generationConfig`
hanya diisi field yang hadir (`temperature`, `topP`,
`maxOutputTokens`, `stopSequences`); tidak ada default yang
dikarang (Gemini punya default server-side).

### 3. Streaming Gemini

Event streamGenerateContent adalah JSON per event (bukan delta
terstruktur): tiap event memuat `candidates[0].content.parts`.
Translator:
- state: `id` (responseId pertama), `model` (nama model dari field
  `modelVersion` bila ada — relay tetap menimpanya dengan alias),
  `finished` flag.
- tiap event dengan candidate → chunk delta teks gabungan parts;
  event dengan `finishReason` ada → chunk itu juga membawa
  `finish_reason` terpetakan + `usage` dari `usageMetadata` bila ada.
- event tanpa candidate → None (dilewati), kecuali membawa usage
  saja → chunk penutup kosong dengan usage.
- di akhir stream, relay tidak punya sinyal eksplisit dari
  translator untuk `[DONE]`… — **decided**: translator tidak
  bertanggung jawab atas `[DONE]`; relay selalu meneruskan
  `[DONE]` upstream apa adanya di mode passthrough dan, di mode
  translated, **relay-lah yang menambahkan `data: [DONE]` saat
  stream upstream berakhir normal bila translator pernah
  menghasilkan ≥1 chunk dan belum ada `[DONE]`**. Ini memperbaiki
  juga kasus Anthropic bila upstream berhenti di message_delta
  tanpa message_stop (saat ini Anthropic bergantung pada
  message_stop; perilaku tambahan ini kompatibel: message_stop
  menghasilkan `[DONE]` dari translator seperti 5b, dan penutup
  relay hanya ditambahkan bila belum pernah dihasilkan).

Hmm — dua sumber `[DONE]` rawan dobel. Lebih aman: translator
mengembalikan sentinel Null pada event penutupnya (Anthropic:
message_stop; Gemini: event ber-finishReason **terakhir** tidak
diketahui translator tanpa lookahead…). **Keputusan akhir**: relay
menjadi satu-satunya sumber `[DONE]` di mode translated:
- Anthropic translator dimigrasikan: message_stop → `None` (bukan
  sentinel lagi) — relay yang menutup. Perilaku klien identik
  (urutan bytes sama: chunk…, lalu `[DONE]` di akhir stream).
- Gemini translator tidak pernah emit sentinel.
- Relay mode translated: saat upstream stream berakhir normal,
  yield `data: [DONE]\n\n` sekali. Bila translator pernah
  menghasilkan sentinel Null (jalur lama yang mungkin masih ada
  dari adapter lain di masa depan) relay menghormatinya dan tidak
  menggandakan.

### 4. URL & auth

`{base_url}/v1beta/models/{upstream_model}:generateContent`
(non-streaming) dan `...:streamGenerateContent?alt=sse` bila body
OpenAI asal punya `stream: true` (adapter mengetahuinya dari body
seperti pola Anthropic 5b).

Auth `x-goog-api-key`. Header dipilih atas query `key=` agar secret
tidak masuk log URL/relay.

### 5. Usage

`extract_usage` yang ada tidak membaca `usageMetadata`; translasi
non-streaming sudah memetakannya ke shape OpenAI sebelum
ekstraksi. Streaming: chunk terakhir hasil translasi membawa
`usage` ala OpenAI — extractor relay membacanya seperti Anthropic.
