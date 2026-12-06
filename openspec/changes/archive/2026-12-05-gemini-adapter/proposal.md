# Proposal — Adapter Gemini (Tahap 5d)

## Why

Gemini (Google AI Studio / generativelanguage API) memakai dialek
yang sangat berbeda dari OpenAI: endpoint
`models/{model}:generateContent`, body `contents[]` + `systemInstruction`
+ `generationConfig`, auth `x-goog-api-key` (atau query `key=` — header
dipilih agar key tidak bocor ke log URL), respons `candidates[]` dengan
`usageMetadata`. Streaming memakai `:streamGenerateContent?alt=sse`
dengan event JSON per-candidate yang strukturnya mirip non-streaming.

## What Changes

- Provider label baru `gemini`; adapter `GeminiProvider`:
  - URL non-streaming: `{base_url}/v1beta/models/{upstream_model}:generateContent`
  - URL streaming: `{base_url}/v1beta/models/{upstream_model}:streamGenerateContent?alt=sse`
  - Auth: header `x-goog-api-key: <pool key>` (tanpa Bearer, tanpa
    query key).
  - Request translation (subset jujur, dinyatakan):
    - `system` messages → `systemInstruction.parts[].text` (digabung `\n`)
    - `user`/`assistant` → `contents[]` dengan `parts[{text}]`;
      `assistant` berlabel `model`. String content verbatim atau
      text-parts saja — part lain → `unsupported_content` 400
      (pola yang sama dengan Anthropic).
    - `temperature`/`top_p` → `generationConfig`
    - `max_completion_tokens`/`max_tokens` → `generationConfig.maxOutputTokens`
    - `stop` → `generationConfig.stopSequences`
    - `tools`/`response_format`/gambar: **tidak** diterjemahkan di 5d;
      content parts non-text ditolak eksplisit, field lain yang tak
      dikenal dibuang dalam translasi (dinyatakan).
  - Response translation:
    - `candidates[0].content.parts[].text` digabung → `choices[0].message.content`
    - `finishReason`: `STOP` → `stop`, `MAX_TOKENS` → `length`,
      `SAFETY`/`RECITATION`/lainnya → `stop` (dinyatakan kasar)
    - `usageMetadata` (`promptTokenCount`/`candidatesTokenCount`/
      `totalTokenCount`) → `usage` ala OpenAI (total fallback jumlah)
    - `responseId` → `id`; tidak ada candidate → content kosong,
      finish `stop`.
  - Streaming: `supports_streaming() = true`. Stream translator
    5d-b: tiap event JSON (satu `GenerateContentResponse`) menjadi
    satu chunk OpenAI dengan delta teks dari candidate pertama;
    event terakhir membawa `finish_reason` + `usage` bila
    `usageMetadata` hadir; relay yang sama menutup dengan `[DONE]`
    saat upstream selesai. Implementasi stream translator di sesi
    yang sama sebagai bagian 5d (folder tugas 2).
- Relay SSE menerima mode translator generik lewat trait provider
  (`fn stream_translator(&self) -> Option<Box<dyn StreamTranslatorTrait>>`)? —
  **Keputusan desain (design.md)**: enum `SseMode` diperluas dengan
  varian `Translated(Box<dyn …>)`… lihat design.md; AnthropicStream
  yang ada dimigrasikan ke trait yang sama agar satu jalur.

## Out of Scope

- Function calling / tools translation.
- Multimodal (inlineData/fileData) — ditolak eksplisit per part.
- Endpoint embeddings Gemini (`embedBatchContents`) — menyusul bila
  kebutuhan nyata; path selain chat ke deployment gemini akan
  menghasilkan URL generateContent yang salah bentuk untuk
  embeddings — **dinyatakan**: gateway tidak memvalidasi pasangan
  endpoint↔provider selain messages-native; operator bertanggung
  jawab memasangkan alias yang benar. (Untuk embeddings, upstream
  menolak 400 dan gateway memfail-fast apa adanya.)

## Roadmap & ADR

- Tahap roadmap: Tahap 5 langkah d.
- ADR: ADR-0009 (tidak berubah).

## Capabilities

### Modified Capabilities

- `proxy-routing`: deployment gemini dilayani lewat translasi generateContent + stream translator.

## Impact

- Kode: `provider/gemini.rs` (baru), `provider/mod.rs` (trait stream translator), `provider/anthropic.rs` (impl trait yang sama), `proxy.rs` (SseMode::Translated generik).
- Test: golden request/response Gemini + golden stream; e2e (header x-goog-api-key, URL generateContent, stream chunks + usage).

## Verification

- [x] `cargo test` hijau (termasuk golden gemini)
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
