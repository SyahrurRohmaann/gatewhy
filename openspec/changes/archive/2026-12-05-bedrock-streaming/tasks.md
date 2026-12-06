# Tasks — Streaming Bedrock (6a)

## 1. Codec event-stream

- [x] 1.1 `provider/eventstream.rs`: CRC32 IEEE (const table), `encode_frame`, `Decoder` inkremental (feed/finish), header value types per spesifikasi publik; batas total_length 16..=16MiB; unit test: vektor CRC vs `zlib.crc32`, round-trip multi-frame, feed terpotong 1-byte-an, prelude CRC korup, message CRC korup, sisa tak utuh saat finish; frame buatan Python independen ter-decode benar

## 2. Translator + adapter

- [x] 2.1 `provider/mod.rs`: trait `FramedTranslator` + `Provider::framed_translator()` default None
- [x] 2.2 `provider/bedrock.rs`: `BedrockStreamTranslator` (messageStart/contentBlockDelta/messageStop/metadata/exception), URL `converse-stream` bila `stream: true`, `supports_streaming() = true`, `framed_translator()` Some

## 3. Relay framed

- [x] 3.1 `proxy.rs`: `SseMode::Framed(...)`; parsing per-frame dari buffer; chunk error terminal menghentikan relay tanpa `[DONE]`; DecodeError → event error terminal; penutup `[DONE]` relay pada akhir normal (5d) berlaku juga framed

## 4. Test

- [x] 4.1 Golden: frame events (dibangun encoder) → chunks OpenAI (termasuk messageStop+usage, metadata usage-only, exception terminal)
- [x] 4.2 E2E: fake Bedrock `converse-stream` dengan framing asli (chunk upstream juga dipotong acak) → klien menerima chunk OpenAI + usage tercatat + tepat satu `[DONE]`; exception frame → error terminal tanpa `[DONE]`; regresi: anthropic/gemini stream tetap hijau

## 5. Verifikasi

- [x] 5.1 `cargo test` penuh hijau (90 unit + 68 e2e + 6+1+6+6 golden + live skip)
- [x] 5.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 5.3 `cargo fmt --check` bersih
- [x] 5.4 `cargo build --release` berhasil
- [x] 5.5 Update docs (04-api-contract bedrock streaming, 11-roadmap, spec)

## Workflow follow-up

- Archive setelah hijau; 6b (strategi metrik) menyusul.
