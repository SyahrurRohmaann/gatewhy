# Design — Adapter Bedrock

## Context

Bedrock adalah adapter pertama yang (a) menandatangani request
kriptografis per-request dan (b) punya streaming biner yang tidak
kompatibel dengan relay SSE teks. Keduanya dinyatakan, bukan
disembunyikan.

## Decisions

### 1. SigV4 signer lokal, tanpa AWS SDK

SHA-256 sudah tersedia (`sha2` crate, dipakai untuk hash key).
HMAC-SHA256 diimplementasikan di atas `sha2` (blocksize 64, ipad/
opad) — ~30 baris, teruji melawan vektor resmi AWS SigV4 test suite
(`get-vanilla`).

Signing path (AWS4-HMAC-SHA256):

- payload hash: `sha256(body_json_bytes)` → header
  `X-Amz-Content-Sha256`.
- canonical request: `POST\n/model/{enc}/converse\n\n{headers}\n{signed}\n{payloadhash}`
  dengan header yang ditandatangani: `content-type`, `host`,
  `x-amz-content-sha256`, `x-amz-date`, (+ `x-amz-security-token`
  bila ada). Host diambil dari URL `base_url` (scheme+authority).
- scope: `{yyyymmdd}/{region}/bedrock/aws4_request`.
- Authorization: `AWS4-HMAC-SHA256 Credential={ak}/{scope}, SignedHeaders={…}, Signature={hex}`.

Timestamp `X-Amz-Date` = waktu signing (UTC sekarang). Tidak ada
jam yang dapat diinjeksikan dari config — demi testabilitas signer
murni menerima `now: DateTime`-ekuivalen sebagai parameter
(`(unix_secs)`), adapter mengisinya dengan waktu sistem. Golden
vektor memakai waktu tetap.

### 2. Format pool key & kegagalan format

Pool key bedrock = `accessKeyId:secretAccessKey`. Adapter yang
tidak menemukan `:` (atau bagian kosong) menghasilkan body sentinel
`__invalid_upstream_key__: true`; proxy menerjemahkannya menjadi
503 `upstream_key_malformed` — ini kesalahan konfigurasi operator
(bukan klien), jadi bukan 400 dan bukan kegagalan diam-diam yang
terus-menerus memukul upstream.

### 3. `region` wajib untuk bedrock; host tetap dari `base_url`

Validasi config: provider `bedrock` tanpa `region` (absen/kosong/
tak URL-aman) ditolak saat load. Gateway tidak merekonstruksi host
regional dari region (satu sumber kebenaran host: `base_url`
deployment) — region hanya masuk signing scope. `session_token`
opsional untuk kredensial sementara; bila disetel ikut dalam
canonical headers.

### 4. Encoding modelId

`upstream_model` dapat berupa ARN atau `region.model-id` inference
profile yang mengandung `/` dan `:`. Path Converse AWS menerima
modelId yang di-URL-encode. Encoding minimal: `%` → `%25`,
`/` → `%2F`, `?` → `%3F`, `#` → `%23`, spasi → `%20` (sisanya
dibiarkan — termasuk `:` untuk ARN, sesuai preseden path style
Bedrock). Dinyatakan apa adanya; golden menguncinya.

### 5. Streaming ditolak dengan jujur

`supports_streaming() = false` → jalur penolakan 5a yang sudah ada
(400 `streaming_not_supported` sebelum upstream). Framing
event-stream (biner, length-prefixed dengan prelude CRC) tidak
masuk relay teks; dicatat sebagai kandidat Tahap 6.

### 6. Translasi body/response mengikuti pola Anthropic/Gemini

Text-only, sentinel `unsupported_content` yang sama, finish
mapping dinyatakan, usage dipetakan dari `usage{inputTokens,
outputTokens,totalTokens}` (fallback bila tidak lengkap).
