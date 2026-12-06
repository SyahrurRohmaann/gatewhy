# Tasks — Streaming Anthropic (5b)

## 1. Translator

- [x] 1.1 `provider/anthropic.rs`: `StreamTranslator` (state id/model/input_tokens) + `translate(event) -> Option<Value>`; `supports_streaming() = true`; pasangkan `stream: true` pada body Messages di build_request bila `stream` pada body OpenAI asal — golden tests (3.1)

## 2. Integrasi relay

- [x] 2.1 `proxy.rs`: `rewrite_sse` menerima mode translator; deployment anthropic non-native memakai AnthropicStream; native messages memakai passthrough verbatim (penolakan stream native di handler diangkat)
- [x] 2.2 Penolakan `streaming_not_supported` di loop deployment hanya berlaku bila adapter supports_streaming() == false

## 3. Test

- [x] 3.1 Golden stream: urutan event (message_start, text_delta×2, message_delta(stop+usage), message_stop) → urutan chunk + [DONE]
- [x] 3.2 E2E: fake SSE Anthropic → klien menerima chunk OpenAI ter-rewrite alias, usage tercatat, [DONE]; native stream diteruskan verbatim (event `event:`/`data:` Messages utuh)

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (77 unit + 63 e2e + 6 golden + live skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (04-api-contract streaming anthropic, 11-roadmap)

## Workflow follow-up

- Archive setelah hijau; Azure (5c) menyusul.
