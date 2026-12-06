# 02 — Requirements (brief dipetakan ke stack ini)

Dokumen ini adalah jawaban atas brief P0/P1/P2 + NFR + edge cases yang
diberikan operator. Setiap item brief dipetakan ke status nyata di codebase
Rust ini:

- ✅ **Ada** — terimplementasi dan ter-cover test (unit/e2e).
- ⚠️ **Sebagian** — fondasinya ada, kontraknya belum penuh.
- ❌ **Belum** — tidak ada; dikerjakan sesuai urutan [11-roadmap.md](11-roadmap.md).
- ⛔ **Di luar scope** — ditolak secara sadar untuk saat ini (ADR), bukan wajib.

Kolom "Di mana" menunjuk modul/fungsi agar reviewer tidak perlu menebak.
Spec formalnya ada di `openspec/specs/` — dokumen ini tidak menggantinya.

## 1. P0 — Wajib Ada (MVP)

### 1.1 Kompatibilitas API

| Item brief | Status | Di mana / catatan |
|---|---|---|
| `POST /v1/chat/completions` OpenAI, streaming + non-streaming | ✅ | `proxy.rs: chat_completions`, `relay_stream`, `relay_json`; router di `lib.rs` (GET juga diterima) |
| `POST /v1/embeddings` | ❌ P0-remain | Belum ada route. Masuk roadmap tahap 2 bersama `/v1/completions` |
| `GET /v1/models` (sesuai izin key) | ⚠️ | Ada (`models_list`), tapi daftar = semua alias terkonfigurasi; "sesuai izin key" butuh virtual key (P1) |
| `POST /v1/completions` (legacy) | ❌ P0-remain | Belum ada route; legacy text-completions, prioritas rendah |
| Native `POST /v1/messages` (Anthropic) | ⛔ scope | Butuh provider adapter + translasi. ADR-0002. Roadmap tahap 5 |
| Passthrough field tak dikenal | ✅ | Body `serde_json::Value` di-clone; hanya `model` + `messages` yang disentuh |
| Error dinormalisasi OpenAI-style + status tepat | ✅ | Error gateway-generated memakai envelope penuh `{message,type,code,param}` (change `error-envelope`). Body error upstream tetap passthrough apa adanya secara sadar (lihat 04) |

### 1.2 Provider Adapter

| Item brief | Status | Di mana / catatan |
|---|---|---|
| OpenAI & OpenAI-compatible (vLLM, Ollama, LM Studio, Together, Groq, DeepSeek, OpenRouter, Mistral) | ✅ | Satu dialek OpenAI; variasi antar-provider ditangani lewat `base_url` + alias. Beda auth/header khusus provider **belum** dimodelkan |
| Anthropic (translasi OpenAI ⇄ Messages, system prompt, `max_tokens` wajib) | ⛔ scope | ADR-0002. Stub seam disiapkan di roadmap tahap 5 |
| Google Gemini / Vertex AI | ⛔ scope | Sama seperti di atas |
| Azure OpenAI (deployment, `api-version`, auth beda) | ⛔ scope | Butuh adapter; base_url saja tidak cukup |
| AWS Bedrock (SigV4) | ⛔ scope | Butuh signing; tidak bisa passthrough |
| Mekanisme provider baru (trait + registry) | ❌ | Belum ada trait. Prasyarat: ADR-0002 direvisi via change khusus |

### 1.3 Streaming

| Item brief | Status | Di mana / catatan |
|---|---|---|
| Proxy SSE tanpa buffering penuh | ✅ | `rewrite_sse` (async-stream), per-baris `data:`; sisa tak lengkap di-carry antar chunk TCP |
| Batalkan upstream saat client disconnect | ⚠️ | Drop body stream menghentikan pull; belum ada `tokio::select!` eksplisit + cancel token. Lihat 08 |
| Heartbeat/keep-alive, handling `[DONE]` | ⚠️ | `[DONE]` diteruskan apa adanya. Heartbeat (komentar `: ping`) **belum** disuntikkan |
| Backpressure benar | ⚠️ | Mengikuti pull `Body::from_stream`; tidak ada antrean tak terbatas. Belum diuji beban |
| Usage dari chunk terakhir (`stream_options.include_usage`) | ❌ P0-remain | Gateway tidak meng-inject dan tidak mencatat usage. Roadmap tahap 1 |
| Translasi event stream antar format | ⛔ scope | Hanya ada satu format (OpenAI). Rewrite `model` per chunk = satu-satunya transformasi |
| Error di tengah stream = event error valid | ⚠️ | Error chunk → `io::Error` ke client (stream putus). Belum ada event SSE `error` terstruktur |
| `X-Accel-Buffering: no` | ❌ P0-remain | Header belum diset; wajib saat di belakang nginx/Envoy. Roadmap tahap 1 |

### 1.4 Fitur Request

| Item brief | Status | Di mana / catatan |
|---|---|---|
| Tool/function calling (+ streaming, parallel) | ✅ passthrough | Field `tools`/`tool_choice`/`tool_calls` tidak disentuh; diteruskan & di-relay verbatim (kecuali field `model`). Belum ada test khusus tool-call — tambah di tahap 1 |
| Vision / input gambar (URL + base64) | ✅ passthrough | `messages[].content` parts diteruskan utuh; batas body 16 MiB berlaku |
| JSON mode & structured output | ✅ passthrough | `response_format` diteruskan; tidak ada validasi gateway atas skema |
| `temperature, top_p, max_tokens, stop, seed, logprobs, n` | ✅ passthrough | Semua field bebas diteruskan. `n > 1` tidak dipecah gateway (semantik upstream) |
| Reasoning/thinking models | ✅ passthrough | Field `reasoning*` diteruskan; token dihitung upstream |

Prinsipnya: gateway **tidak** memvalidasi parameter generasi. Validasi hanya
atas `messages` (wajib array) dan resolusi alias model. Itu keputusan sadar —
gateway yang terlalu pintar akan menolak request valid dari SDK baru.

### 1.5 Autentikasi & Otorisasi

| Item brief | Status | Di mana / catatan |
|---|---|---|
| Virtual API key `sk-...` terkelola, terpisah dari key provider | ⚠️ | Hanya **satu** gateway key bersama (`[auth].gateway_key`). Verifikasinya memakai hash SHA-256 constant-time. Virtual key per-klien = P1 |
| Simpan hanya hash, tampilkan sekali | ⚠️ | Pool key diindeks `SHA-256(key)[..16hex]` untuk state; plaintext tetap di memori sebagai `SecretString`. Gateway key diverifikasi lewat hash constant-time sejak ADR-0006 |
| Key: nama, owner, expiry, allowlist model, aktif/nonaktif | ⚠️ | Pool key punya `name` + `weight`. Sisanya belum. `owner`/expiry/allowlist adalah milik virtual key (P1) |
| Master/admin key untuk Admin API | ❌ P1 | Belum ada Admin API |
| Key provider terenkripsi saat disimpan, tidak masuk log | ⚠️ | Tidak masuk log ✅ secara struktural (`SecretString` teredaksi; tidak ada jalur `tracing` yang mencetak key). Enkripsi at-rest/secret manager ❌ — mitigasi saat ini: referensi `env:VAR`, file secret diabaikan git, dan `.env.example` tanpa nilai |

### 1.6 Routing & Resiliensi

| Item brief | Status | Di mana / catatan |
|---|---|---|
| Model alias + model group | ⚠️ | Alias ✅ (`models.aliases`). Group (satu alias → banyak deployment) ❌ — saat ini 1 alias = 1 upstream model |
| Timeout connect/total per model | ⚠️ | Global: `connect_timeout_secs` (15 di prod) + `request_timeout_secs` (180) di reqwest client. Per-model ❌. TTFT/idle-stream timeout ❌ |
| Retry exponential backoff + jitter, hanya error aman | ⚠️ | Retry ada (`max_retries`, default 2) untuk 5xx/timeout/transport; 429/auth rotate. **Backoff antar-attempt dan jitter belum ada** — retry langsung. Perbaikan: roadmap tahap 1 |
| Hormati `Retry-After` upstream | ❌ P0-remain | Header diteruskan ke klien pada error terakhir, tapi **tidak** dipakai untuk menjadwalkan retry/cooldown. Roadmap tahap 1 |
| Fallback chain antar model/provider | ❌ | Yang ada: fallback antar **key** untuk model yang sama. Fallback antar-model butuh group (tahap 3) |
| Circuit breaker + cooldown deployment bermasalah | ⚠️ | Cooldown/retire per-**key** ✅ (60→120→240→300s; retire 30m). Circuit breaker per-deployment ❌ (tidak ada konsep deployment) |
| Jangan retry setelah stream mulai terkirim | ✅ | Keputusan retry hanya pada status respons awal, sebelum `relay_stream`. Sekali 2xx + stream dimulai, tidak ada retry |

### 1.7 Rate Limiting

| Item brief | Status | Di mana / catatan |
|---|---|---|
| RPM/TPM per key/user/team/model | ❌ P1 | Yang ada hanya proteksi reaktif per pool-key (cooldown 429) |
| Batas concurrent request | ❌ P1 | Belum ada semaphore per key/klien |
| Header `x-ratelimit-*` + 429 `Retry-After` | ⚠️ | Header upstream diteruskan (`preserve_headers`); gateway tidak menghasilkan header rate-limit sendiri |
| Backend in-memory / Redis (Lua atomik) | ❌ | In-memory `DashMap` untuk state pool; rate limit terdistribusi = P2 cluster |

### 1.8 Observability Dasar

| Item brief | Status | Di mana / catatan |
|---|---|---|
| Request ID generate + propagate `x-request-id` | ⚠️ | Header upstream diteruskan ke klien. Gateway belum men-generate bila absen, belum propagate ke upstream/log |
| Structured logging JSON + tracing | ⚠️ | `tracing_subscriber` fmt (bukan JSON di prod saat ini), filter via `RUST_LOG`. JSON output = tahap 1 |
| Metrics Prometheus (count, latency p50/95/99, TTFT, token, error by model/provider/key) | ❌ P1 | Belum ada. Dimensi `provider` butuh multi-provider dulu |
| `/health` liveness + `/ready` readiness (cek DB/Redis) | ⚠️ | `GET /healthz` ✅ (200 `ok`, tanpa auth). `/ready` ❌ — tidak ada dependensi eksternal untuk dicek; cek "pool punya ≥1 key available" adalah kandidat `/ready` |
| Usage per request (model, token, latency, status, biaya, key) | ❌ P1 | Belum dicatat. Prasyarat: ambil `usage` (tahap 1) |

### 1.9 Operasional

| Item brief | Status | Di mana / catatan |
|---|---|---|
| Config file + override env, referensi secret `os.environ/KEY` | ⚠️ | TOML + hot reload ✅. Referensi secret `env:NAME` ✅ (ADR-0006). Override env per-field non-secret ❌ (belum diminta). `RUST_LOG` via env ✅ |
| Graceful shutdown (tunggu stream selesai) | ✅ | `with_graceful_shutdown` + sinyal SIGINT/SIGTERM; drain teruji e2e (change `graceful-shutdown`) |
| TLS (rustls) / di belakang LB + HTTP/2 | ⚠️ | Upstream TLS via rustls ✅. Listener plaintext di `127.0.0.1:8080` — terminasi TLS diasumsikan di LB/reverse-proxy depan. HTTP/2 ke upstream: default reqwest |
| Batas body request, batas header | ⚠️ | Body: `RequestBodyLimitLayer` + cap baca 16 MiB di handler ✅. Batas header: default hyper |
| Dockerfile multi-stage (distroless/scratch), build statis musl | ⚠️ | Dockerfile multi-stage ✅ di root (glibc debian-slim, non-root). Build statis musl/distroless ❌ (belum dibutuhkan; glibc cukup untuk binary yang sama) |

## 2. P1 — Sangat Disarankan

Semua P1 berlabel ❌ kecuali fondasinya. Urutan dan prasyaratnya di
[11-roadmap.md](11-roadmap.md); ringkasan status:

| Area | Status di gateway ini |
|---|---|
| 2.1 Load balancing multi-deployment (round-robin/weighted/least-busy/latency/priority/cost), health-aware, sticky, context-aware | Weighted-random antar-**key** ✅; sisanya ❌ (butuh konsep deployment = tahap 3) |
| 2.2 Tabel harga, biaya per request, budget per key/user/team, alert, token counting lokal | ❌ semua (tahap 4). Token counting lokal juga fallback usage yang hilang |
| 2.3 Cache exact/semantic, TTL, bypass, replay stream | ❌ semua (tahap 4, opsional). Jangan cache sebelum budget/usage benar |
| 2.4 Multi-tenancy org→team→user→key, RBAC, Admin API + OpenAPI, audit log, dashboard, SSO/OIDC | ❌ semua (tahap 4). Dimulai dari virtual key, bukan dari dashboard |
| 2.5 Guardrails: redaksi PII, prompt-injection detection, moderation, batas per key, IP allowlist, CORS, secret scrubbing, privacy mode, secret manager, SSRF, security headers | ❌ semua (tahap 4). Yang **sudah** berlaku sebagai aturan kode: secret tidak ke log (09-security) |
| 2.6 Request log store (Postgres/ClickHouse/S3), async batched, OpenTelemetry, exporter Langfuse/Helicone/Datadog/webhook, `x-metadata-*` | ❌ (tahap 4). `tracing` adalah fondasi span-nya nanti |
| 2.7 Endpoint tambahan: `/v1/responses`, images, audio, moderations, rerank | ❌ (tahap 2 untuk yang OpenAI-compatible murni: embeddings/completions/responses/moderations; sisanya tahap 6) |

## 3. P2 — Lanjutan / Pembeda

Semua ❌. Tidak ada yang dikerjakan sebelum P0-remain dan P1 fondasi selesai:

Batch/Files API, Realtime WebSocket, MCP gateway, canary/A-B/shadow, request
hedging, smart routing, antrean prioritas + load shedding, prompt management,
plugin WASM/Rhai/Lua, mode cluster, GitOps, replay/eval, multi-region residency,
self-hosted model management, CLI/SDK admin, Helm/K8s HPA, HTTP/3.

Dua yang paling masuk akal lebih dulu bila P1 selesai: **hot reload sudah ada**
(jadi GitOps tinggal soal sumber file) dan **cluster state via Redis** (karena
pool/cooldown saat ini murni in-memory per proses — dua instance = dua
kebenaran). Keduanya tetap P2.

## 4. Non-Fungsional

| Syarat brief | Status |
|---|---|
| Overhead < 1–5 ms p99 di luar upstream; puluhan ribu stream; zero-copy `Bytes` | ⚠️ Stream memakai `Bytes` per baris; body request di-buffer (≤16 MiB) karena perlu rewrite `messages`. Benchmark criterion awal ✅ (`gateway/benches/proxy_bench.rs`, request penuh ~269µs median lokal) + smoke load ✅ (`tools/smoke/`). Klaim "ribuan koneksi" **belum terverifikasi**, jangan ditulis sebagai fakta |
| Tidak ada `unwrap()/panic` di jalur request; error `thiserror`; `tokio::select!` cancellation | ✅ Error startup eksplisit (`build_client` Result), `thiserror` di config/client, cancel saat disconnect teruji (tokio timeout/select di relay + e2e disconnect) |
| `cargo audit` + `cargo deny` di CI; `#![forbid(unsafe_code)]`; rustls tanpa OpenSSL | ✅ Ketiganya: forbid aktif, audit/deny hijau lokal dan dijadwalkan CI, rustls via fitur reqwest |
| Testing: unit translasi golden-file, integration mock upstream, streaming, proptest/fuzz, load+bench, contract SDK resmi | ⚠️ Unit ✅ + e2e fake-upstream ✅ (30 test) + bench/smoke ✅. Golden-file ❌ (belum ada translasi format), proptest/fuzz ❌, contract SDK ❌ (tahap 5) |
| Docs: README, contoh config, OpenAPI Admin, panduan provider, ADR | ⚠️ README + `config.example.toml` + ADR ✅ (set docs ini). OpenAPI admin & panduan provider ❌ (ikut fiturnya) |
| CI/CD: fmt, clippy `-D warnings`, test, multi-arch, container rilis | ⚠️ `.github/workflows/ci.yml` ✅ (fmt/clippy/test/audit/deny/docker+gitleaks). Multi-arch ❌ (runner tunggal saat ini — cukup sampai ada kebutuhan rilis) |

## 5. Edge cases

Daftar edge case brief dan keputusan gateway ini ada di dokumen terpisah:
[12-edge-cases.md](12-edge-cases.md). Ringkasannya: parser SSE stateful ✅,
disconnect-cancel ⚠️, usage fallback ❌, tool-call fragmen ✅ passthrough,
hop-by-hop headers ✅, Authorization klien tidak diteruskan ✅, beda semantik
provider ⛔ scope, 429 gateway vs upstream ⚠️ (belum dibedakan di metrik
karena metrik belum ada).

## Aturan kepatuhan dari dokumen ini

1. Item berstatus ✅ tidak boleh regresi tanpa spec change + test yang gagal
   dulu (red) lalu hijau (green).
2. Item ❌ P0-remain adalah satu-satunya pekerjaan "P0" yang tersisa; jangan
   mulai P1 sebelum itu selesai kecuali dinyatakan eksplisit di change proposal.
3. Menambah item ⛔ scope berarti merevisi ADR terkait — bukan sekadar menulis kode.
