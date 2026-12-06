# Tasks — Adapter Gemini (5d)

## 1. Trait stream translator generik

- [x] 1.1 `provider/mod.rs`: `StreamTranslatorTrait` + `Provider::stream_translator()` default None; AnthropicProvider mengimplementasikannya (message_stop tetap sentinel; relay juga menutup `[DONE]` — tanpa dobel, teruji)
- [x] 1.2 `proxy.rs`: `SseMode::Translated(Box<dyn StreamTranslatorTrait>)` menggantikan varian Anthropic; mode dipilih dari `provider.stream_translator()` untuk non-native; relay menutup translated stream dengan satu `data: [DONE]` saat upstream berakhir normal (tanpa dobel bila translator pernah emit sentinel)

## 2. Adapter Gemini

- [x] 2.1 `provider/gemini.rs`: `translate_chat_request` (system→systemInstruction, roles→contents, generationConfig), `translate_generate_response` (candidates→choices, usageMetadata→usage), stream translator (`GeminiStreamTranslator`), `GeminiProvider` (URL generateContent/streamGenerateContent?alt=sse, header `x-goog-api-key`), part non-text → sentinel unsupported (pola anthropic)
- [x] 2.2 `provider/mod.rs`: route label `gemini`

## 3. Test

- [x] 3.1 Golden: request.in/out, response.in/out, stream.events/chunks (termasuk event ber-finishReason membawa usage; part `thought` dilewati — kebocoran konten pemikiran ditangkap golden pada run pertama dan diperbaiki di translator)
- [x] 3.2 E2E: fake Gemini — header `x-goog-api-key` tanpa Bearer, URL `:generateContent`, body contents/systemInstruction/generationConfig, respons OpenAI-shaped; streaming SSE → chunk OpenAI + usage + `[DONE]`; regresi Anthropic stream tetap hijau (penutup relay)

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (78 unit + 65 e2e + 6 golden anthropic + 1 golden azure + 6 golden gemini + live skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (04-api-contract gemini, 11-roadmap, config.example)

## Workflow follow-up

- Archive setelah hijau; Bedrock (5e) menyusul.
