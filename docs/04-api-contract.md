# 04 — Kontrak API

Kontrak ini mendeskripsikan perilaku **aktual** gateway. Spesifikasi formal:
`openspec/specs/proxy-routing/spec.md`.

## Endpoint

| Method & path | Auth | Perilaku |
|---|---|---|
| `POST /v1/chat/completions` | Bearer gateway key | Teruskan ke `{upstream.base_url}/v1/chat/completions`. Body JSON dengan `messages` array wajib. `stream:true` → SSE relay; tanpa → JSON relay |
| `GET /v1/chat/completions` | Bearer gateway key | Router menerima GET juga (handler sama). Klien normal memakai POST; GET dipertahankan agar tidak mematahkan probe/tooling yang salah metode |
| `POST /v1/embeddings` (+ GET) | Bearer gateway key | Teruskan ke `{upstream.base_url}/v1/embeddings`. `input` wajib (string/array string); `model` diresolve lewat alias; **tanpa** prompt injection; tidak streaming |
| `POST /v1/completions` (+ GET, legacy) | Bearer gateway key | Teruskan ke `{upstream.base_url}/v1/completions`. `prompt` wajib; `stream:true` → SSE relay seperti chat; **tanpa** prompt injection |
| `POST /v1/responses` (+ GET) | Bearer gateway key | Teruskan ke `{upstream.base_url}/v1/responses`. `input` wajib ada; `stream:true` → SSE relay (rewrite `model` level atas **dan** `response.model`); `instructions` verbatim; **tanpa** prompt injection |
| `POST /v1/moderations` (+ GET) | Bearer gateway key | Teruskan ke `{upstream.base_url}/v1/moderations`. `input` wajib; `model` **opsional** (diresolve bila ada, tidak dikarang bila absen); tanpa injeksi/streaming |
| `POST /v1/messages` (+ GET) | Bearer gateway key | Native Anthropic: `model` wajib ter-resolve ke deployment `provider = "anthropic"`; body diteruskan verbatim dengan auth Anthropic, termasuk `stream:true` (relay SSE verbatim, 5b) |
| `GET /v1/realtime?model=<alias>` (WebSocket upgrade) | Bearer gateway key | Proxy WebSocket transparan ke `{base_url}/v1/realtime?model=<upstream>` (7d); hanya deployment OpenAI-compatible, satu API key per sesi (sticky). Frame diteruskan apa adanya; usage dicatat dari event `response.done` |
| `GET /v1/models` | Bearer gateway key | `{"object":"list","data":[{"id":<alias>,"object":"model","created":0,"owned_by":"gateway"}]}` untuk setiap alias terkonfigurasi. **Bukan** daftar upstream — tidak pernah memanggil upstream |
| `GET /` | Tanpa auth (halaman statis) | Konsol web Papan Pool (web-console): HTML ter-embed di binary, data hidup dari `/metrics` + `/healthz` yang sama. Model kepercayaan sama seperti `/metrics` (lokal saja) |
| `GET /pool`, `/model`, `/log`, `/settings`, `/providers`, `/providers/detail`, `/deployments`, `/profiles`, `/semantic`, `/realtime`, `/share` | Tanpa auth untuk halaman; aksi admin memakai token dari tab | Halaman konsol lanjutan (web-pages): file ter-embed per halaman; data hidup dari `/metrics`, `/healthz`, `/v1/models`, `/_admin/v1/*` yang sudah ada. Token admin hanya di memori tab, tidak pernah disimpan halaman |
| `GET /healthz` | Tanpa auth | `200` body `ok` selama proses hidup. Tidak mengecek pool/DB/Redis (tidak ada dependensinya) |
| `GET /metrics` | Tanpa auth (lokal saja) | Teks Prometheus dari usage store + gauge pool/circuit (change `metrics-ready`). Jangan ekspos langsung ke internet |
| `GET /ready` | Tanpa auth (lokal saja) | `200 ready` bila ≥1 deployment punya key available; selain itu `503` ber-envelope `not_ready`. Beda semantik dari `/healthz` (liveness) |
| `/_admin/v1/*` | Master key saja (client key → 403, tanpa auth → 401) | Admin API: `client-keys` (GET/POST `token_once`/DELETE), `pricing` (GET/PATCH), `usage`, `audit`, `openapi.json`. Mutasi lewat swap tervalidasi; **memory-only** (reload dari disk menimpanya) |
| `POST /_admin/v1/shares` | Master/Admin | Buat share persisten (7e): snapshot bebas-secret dari alias terdaftar; respons `201 {id, url}`. Hanya Admin (Write) |
| `GET /_admin/v1/shares` | Master/Admin/Member | Daftar share yang ada (ringkasan tanpa isi) |
| `DELETE /_admin/v1/shares/{id}` | Master/Admin | Cabut share (file dihapus; baca berikutnya 404) |
| `GET /share/{id}` (+ `?format=json`) | Bearer gateway key (identitas apa pun) | Halaman baca read-only snapshot share (HTML statis default; JSON dengan `?format=json`). Tanpa auth → 401; tak ada/kedaluwarsa → 404. Survive restart (file di `[share].data_dir`) |
| Path lain | — | `404` envelope penuh `route_not_found` (lihat bagian Error) |

Semua endpoint selain `/healthz` butuh auth. Token `Bearer …` di-hash
SHA-256 lalu dibandingkan constant-time dengan hash gateway key yang
tersimpan (ADR-0006); token salah hilang → `401` `invalid gateway key`
dan upstream **tidak** dihubungi.

## Request chat completions

Yang dilakukan gateway terhadap body klien:

1. Parse JSON. Gagal → `400 invalid JSON body`.
2. Wajib `messages` berupa array. Absen/salah tipe → `400 messages array required`.
3. Resolve `model` lewat `models.aliases`. Tidak dikenal → `400 unknown model alias`.
4. Tulis ulang `model` menjadi nama upstream.
5. Bila alias ter-flag `[prompt.inject]` dan `[prompt].system_prompt` non-kosong
   → sisipkan system message operator (detail [05](05-prompt-injection.md)).
6. **Field lain tidak disentuh sama sekali** — `tools`, `response_format`,
   `reasoning`, `stream_options`, parameter sampling, dsb. diteruskan verbatim.
   Inilah jaminan forward-compatibility.

Di luar itu, gateway tidak memvalidasi: isi pesan, `max_tokens`, `n`, skema
tool, atau konten multimodal adalah urusan upstream.

## Response

### Non-streaming

- Status & header upstream diteruskan (kecuali hop-by-hop, lihat bawah),
  termasuk `x-request-id` dan header rate-limit upstream.
- Field `model` pada body JSON ditulis ulang menjadi alias yang dipakai klien.
- Body yang bukan JSON diteruskan apa adanya.

### Provider selain OpenAI (ADR-0009)

- **Anthropic**: `provider = "anthropic"` — translasi Messages dua arah
  (request, respons, streaming; lihat bawah).
- **Azure OpenAI**: `provider = "azure"` — dialek sama, tanpa translasi
  body; URL `{base_url}/openai/deployments/{deployment}/{path}?api-version={version}`
  (`deployment` dari `deployment_name` atau `upstream_model`; versi
  default `"2024-10-21"`), auth header `api-key` (bukan Bearer).
  Streaming didukung lewat relay SSE passthrough yang sama.
  Detail field: [06-config.md](06-config.md).
- **Gemini**: `provider = "gemini"` — translasi dua arah ke
  `generateContent` (system → `systemInstruction`, sampling →
  `generationConfig`, `usageMetadata` → `usage`), URL
  `{base_url}/v1beta/models/{model}:generateContent` (streaming:
  `:streamGenerateContent?alt=sse`), auth header `x-goog-api-key`.
  Part non-text ditolak 400 `unsupported_content`; part `thought`
  tidak pernah menjadi konten. Tools/multimodal belum (5d).
- **Bedrock**: `provider = "bedrock"` — translasi dua arah ke
  Converse (system → `system`, sampling → `inferenceConfig`), URL
  `{base_url}/model/{modelId}/converse`, auth **SigV4** (pool key
  `accessKeyId:secretAccessKey`; format salah → 503
  `upstream_key_malformed`). Field `region` **wajib** di config
  (signing scope); `session_token` opsional untuk kredensial
  sementara. **Streaming didukung** (6a): `/converse-stream`
  didekode dari framing event-stream biner AWS (CRC32 per frame)
  dan diterjemahkan menjadi chunk OpenAI; exception frame di
  tengah stream mengakhiri stream dengan satu chunk error
  terminal tanpa `[DONE]`. Detail: [06-config.md](06-config.md).

### Streaming (`stream: true`)

- `Content-Type: text/event-stream`, body di-relay per baris `data:`.
- Setiap chunk JSON yang termuat di-parse hanya untuk menulis ulang field
  `model` menjadi alias; chunk yang gagal parse diteruskan **tanpa perubahan
  sepeser pun** — stream tidak pernah rusak karena gateway.
- `[DONE]` dan event lain (`event:`, komentar `:`, baris kosong) diteruskan
  verbatim. Detail dan aturan parser: [08-streaming.md](08-streaming.md).
- **Deployment Anthropic via permukaan OpenAI (5b)**: event Messages
  diterjemahkan per-event menjadi chunk OpenAI (`message_start` →
  chunk awal, `text_delta` → delta konten, `message_delta` → chunk
  penutup dengan `finish_reason` + usage, `message_stop` → `[DONE]`).
  `thinking_delta` dan event tak dikenal **dilewati tanpa chunk**
  (permukaan OpenAI tidak membawa thinking). Klien native
  `/v1/messages` menerima event apa adanya, termasuk thinking.

## Error

Dua keluarga error, jangan dicampur:

**Error gateway** (gateway sendiri yang menolak) memakai envelope penuh
ala OpenAI — `code`/`param` selalu ada (`param` eksplisit `null` bila
tidak relevan):

```json
{"error": {"message": "invalid gateway key", "type": "invalid_request_error", "code": "invalid_api_key", "param": null}}
```

| Status | Kapan | Message | `code` | `param` |
|---|---|---|---|---|
| 400 | Body bukan JSON | `invalid JSON body` | `invalid_json` | `null` |
| 400 | `messages` absen/bukan array | `messages array required` | `missing_messages` | `"messages"` |
| 400 | Alias tak dikenal | `unknown model alias` | `unknown_model_alias` | `"model"` |
| 401 | Token gateway salah atau hilang | `invalid gateway key` | `invalid_api_key` | `null` |
| 404 | Path tidak terdaftar | `route not found` | `route_not_found` | `null` |
| 413 | Body melewati `body_limit_mb` aktif | `body too large` | `payload_too_large` | `null` |
| 401 (sintetis) | Semua key gagal auth | `all keys failed auth` / `auth failed` | `upstream_auth_failed` | `null` |
| 429 (sintetis) | Fallback tanpa body upstream | `rate limited` | `rate_limit_exceeded` | `null` |
| 502 (sintetis) | Upstream error/unreachable | `upstream error` / `upstream unreachable` | `upstream_error` / `upstream_unreachable` | `null` |
| 503 | Tidak ada pool key available dan tidak ada error upstream terakhir dalam request ini | `no healthy key available` | `no_healthy_key_available` | `null` |

**Error upstream** (passthrough): status dan body upstream diteruskan apa
adanya (header hop-by-hop dibuang) — **tidak** dinormalisasi. Body
upstream kosong diganti envelope sintetis
`{"error":{"message":"upstream returned <status>","type":"upstream_error","code":<dari status>,"param":null}}`.

Kegagalan transport (DNS/connect/timeout) setelah semua attempt habis →
`502 upstream unreachable` / `502 upstream error` (sintetis, ber-envelope penuh).

## Header

| Header | Perilaku |
|---|---|
| `Authorization` (request klien) | Dipakai untuk auth gateway; **tidak** diteruskan ke upstream. Upstream menerima pool key terpilih |
| `transfer-encoding`, `connection`, `content-length` (respons upstream) | Dibuang (`preserve_headers`) — framework yang menghitung ulang |
| `x-request-id`, `x-ratelimit-*`, `retry-after` (respons upstream) | Diteruskan ke klien apa adanya. Khusus `x-request-id`: bila upstream sudah membawanya, nilai upstream yang terlihat klien; ID gateway tetap yang tercatat di log |
| `content-type: text/event-stream` | Diset eksplisit pada respons streaming |
| `x-request-id` (request) | Diterima bila valid (≤128 byte printable), selain itu digenerate `req_<32hex>`; diteruskan ke upstream, dikembalikan pada respons, dan tercatat sebagai `request_id` di span/record usage (change `request-id-logging`) |

## Batas

| Batas | Nilai | Sumber |
|---|---|---|
| Ukuran body request | `server.body_limit_mb` MiB (default 16) via `RequestBodyLimitLayer`; handler juga memotong bacaan di 16 MiB | `config.toml`, `lib.rs`, `proxy.rs` |
| Attempt per request | `1 + upstream.max_retries` (default total 3) | `config.toml` |
| Timeout connect / total | `upstream.connect_timeout_secs` / `request_timeout_secs` (default 10 / 120; prod 15 / 180) | reqwest client di `lib.rs` |
