# Proposal — Adapter Bedrock (Tahap 5e)

## Why

Amazon Bedrock adalah adapter terakhir Tahap 5. Dialeknya berbeda
total: JSON REST `POST /model/{modelId}/converse` (streaming:
`/converse-stream` dengan framing event-stream biner AWS), auth
SigV4 (`Authorization: AWS4-HMAC-SHA256 …` + `X-Amz-Date` +
`X-Amz-Content-Sha256`), body `messages[]` ber-role `user`/`assistant`
dengan `content: [{text}]`, `system: [{text}]`, `inferenceConfig`,
respons `output.message.content[].text` + `stopReason` + `usage`.

Dua konsekuensi arsitektural yang dinyatakan di muka:

1. **SigV4 butuh signing** — tidak ada header statis. Adapter
   diizinkan menandatangani request dengan pool key berformat
   `accessKeyId:secretAccessKey` (atau akses key via env-ref seperti
   key lain). Signing dilakukan adapter saat `build_request`
   (timestamp sekarang, canonical request SHA-256, HMAC chain) —
   tanpa dependensi AWS SDK; SHA-2 sudah ada di tree.
2. **Streaming Bedrock adalah framing biner event-stream**, bukan
   SSE teks. Relay SSE saat ini bekerja per baris teks
   (`data:` + newline). Mengadaptasi framing biner ke dalam
   `rewrite_sse` berarti parser framing baru di jalur stream —
   perubahan besar untuk satu adapter. **Keputusan 5e: Bedrock
   non-streaming saja.** `stream: true` ke deployment bedrock
   ditolak 400 `streaming_not_supported` (pola pra-5b Anthropic),
   dinyatakan di spec/docs. Framing biner menyusul sebagai change
   terpisah bila kebutuhan nyata muncul (Tahap 6 kandidat).

## What Changes

- Provider label baru `bedrock`; field config opsional per deployment:
  - `region` (string) — region AWS untuk signing & (opsional) host;
    **wajib** bila provider bedrock (validasi menolak absen/kosong).
    `base_url` tetap sumber host: operator dapat memakai endpoint
    regional eksplisit `https://bedrock-runtime.{region}.amazonaws.com`;
    bila `base_url` {root} tanpa host region… — dinyatakan: gateway
    **tidak** merekonstruksi host dari region; `base_url` harus
    lengkap. `region` hanya untuk signing scope.
  - `session_token` (opsional) — kredensial sementara AWS
    (`x-amz-security-token` ikut ditandatangani).
- Pool key bedrock berformat `accessKeyId:secretAccessKey`
  (pemisah `:` pertama). Format salah → 400 `invalid_upstream_key`?
  — **Keputusan**: adapter gagal-membangun dengan body sentinel
  baru `__invalid_upstream_key__` → proxy menjawab 503
  `upstream_key_malformed` sebelum upstream (konfigurasi operator
  salah, bukan kesalahan klien — dinyatakan, tidak menyamar 400).
- Adapter `BedrockProvider`:
  - URL non-streaming: `{base_url}/model/{upstream_model}/converse`
    (modelId di-URL-encode minimal: `/` → `%2F` untuk ARN/inference
    profiles — dinyatakan).
  - Headers hasil SigV4: `Authorization`, `X-Amz-Date`,
    `X-Amz-Content-Sha256`, `X-Amz-Security-Token` (bila ada),
    `content-type`, `x-request-id` gateway.
  - Service untuk signing scope: `bedrock`.
  - Request translation (subset jujur, pola yang sama):
    - system → `system: [{text}]` (digabung `\n`)
    - user/assistant → `messages[]` `content: [{text}]`;
      string verbatim atau text-parts saja; part lain →
      `unsupported_content` 400.
    - `temperature`/`topP`/`maxTokens`/`stopSequences` →
      `inferenceConfig` (field yang hadir saja; `max_completion_tokens`
      menang atas `max_tokens`, tanpa default karangan).
  - Response translation:
    - `output.message.content[].text` digabung →
      `choices[0].message.content`
    - `stopReason`: `end_turn`/`stop_sequence` → `stop`,
      `max_tokens` → `length`, `tool_use` → `tool_calls`,
      lainnya → `stop` (dinyatakan kasar)
    - `usage.inputTokens/outputTokens/totalTokens` → `usage` OpenAI
    - `id`: respons Converse tidak membawa id request yang stabil —
      `id` diisi dari header respons upstream `x-amzn-requestid`
      bila ada… translator tidak punya akses header. **Keputusan**:
      `id` = `null`→ diisi caller? — translator mengisi `id` dari
      body field `requestId` bila hadir, else null. (Dinyatakan;
      klien OpenAI umumnya tidak bergantung padanya.)
  - Streaming: **ditolak** `supports_streaming() = false` (di atas).

## Out of Scope

- Framing event-stream biner (`converse-stream`) — change tersendiri.
- Refresh kredensial / STS / instance metadata credential chain.
- Endpoint Bedrock non-Converse (embedding/image/invoke generik).

## Roadmap & ADR

- Tahap roadmap: Tahap 5 langkah e.
- ADR: ADR-0009 (tidak berubah); catatan framing biner → roadmap Tahap 6.

## Capabilities

### Modified Capabilities

- `proxy-routing`: deployment bedrock dilayani lewat translasi Converse + SigV4 (non-streaming).

## Impact

- Kode: `provider/bedrock.rs` (baru, termasuk SigV4 signer — SHA-256/HMAC dari crate `sha2` yang sudah ada + implementasi HMAC manual di atasnya), `provider/mod.rs`, `config.rs` (field `region`/`session_token` + validasi URL-aman/region-wajib-untuk-bedrock), `proxy.rs` (sentinel `__invalid_upstream_key__` → 503).
- Test: golden request/response Converse; unit SigV4 (canonical request melawan vektor AWS yang diterbitkan); e2e fake Bedrock memverifikasi header signing hadir & dapat diverifikasi ulang oleh fake (recompute signature di test) — tanpa kredensial nyata.

## Verification

- [x] `cargo test` hijau (termasuk golden bedrock + vektor SigV4)
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
