# 11 — Roadmap

Urutan ini mengikat. Setiap tahap = satu atau lebih OpenSpec change; jangan
melompat tahap sambil meninggalkan tahap sebelumnya setengah jadi di jalur
request. Tahap selesai = spec + kode + test + docs diperbarui bersamaan.

## Tahap 0 — Bereskan drift (segera, kecil) ✅ SELESAI 2026-12-05

- [x] OpenSpec change perbaikan spec `prompt-injection`: requirement append →
  insert-di-index-0 sesuai kode + test. Archive
  (`openspec/changes/archive/2026-12-05-fix-prompt-injection-spec-drift/`).
- [x] Hygiene secret: `.gitignore` mencakup `config.toml`/`*.local.toml`/.env;
  `config.example.toml` dan `.env.example` hanya placeholder. (Commit Git
  menyusul saat repository diinisialisasi.)

## Tahap 1 — P0-remain (hardening jalur yang ada) ✅ SELESAI 2026-12-05

Audit akhir: fmt/clippy/test (53 unit + 30 e2e) hijau, bench criterion
terkompilasi, `cargo audit` 0 kerentanan, `cargo deny` ok, smoke binary
lulus. Build image Docker terverifikasi oleh job CI `docker` (daemon
tidak berjalan di mesin dev). Berikutnya: Tahap 2.

Syarat masuk: tahap 0 selesai. Urutan di dalam tahap boleh diatur, isinya tidak:

1. ✅ **Cooldown dihormati `Retry-After`** + backoff eksponensial+jitter
   antar-attempt (change `retry-after-backoff`): cooldown =
   `min(max(tangga, hint), max_cooldown_secs)`; jeda penuh-jitter dari
   `retry_backoff_base_ms`/`retry_backoff_max_ms`.
2. ✅ **Streaming benar** (change `streaming-hardening`): `X-Accel-Buffering: no`,
   heartbeat SSE (`stream_heartbeat_secs`), event error mid-stream
   terstruktur, cancel teruji saat disconnect, test fragmen tool-call.
3. ✅ **Usage dasar** (change `usage-basic`): inject
   `stream_options.include_usage` bila klien tidak menyetelnya (opt-out
   `false` dihormati); ekstraksi usage + satu event `tracing` terstruktur
   per request selesai. Persistensi/biaya tetap Tahap 4.
4. ✅ **Request ID + log JSON** (change `request-id-logging`): ID klien
   valid (≤128 byte printable) dipertahankan, selain itu digenerate
   `req_<32hex>`; sama di header respons, panggilan upstream, span
   `request`, dan record usage. `GATEWAY_LOG_FORMAT=json` untuk output JSON.
5. ✅ **Graceful shutdown** (change `graceful-shutdown`): SIGINT/SIGTERM
   memicu drain via `with_graceful_shutdown` — stream aktif selesai,
   koneksi baru ditolak; watcher + health probe berhenti bersama proses.
   Batas waktu paksa tetap domain supervisor.
6. **Body limit tunggal** dari config aktif (konstanta 16 MiB di handler
   dihapus; nilai `0` ditolak; perubahan limit ikut hot reload).
   ✅ Selesai lebih awal sebagai fondasi ADR-0006: constant-time compare
   gateway key, referensi secret `env:VAR`, tipe `SecretString` dengan
   `Debug` teredaksi, dan validasi menolak secret/nama pool key kosong
   atau duplikat.
7. ✅ **Reload memperbarui client** (change `reload-client`): client
   dibangun ulang dari config baru sebelum swap; gagal build → seluruh
   reload ditolak, config+pool+client lama utuh. Proxy/timeout kini
   berlaku tanpa restart.
8. ✅ **Error envelope penuh** (change `error-envelope`): error gateway
   memakai `{message,type,code,param}` ala OpenAI; body passthrough
   upstream tidak disentuh.
9. ✅ **Ganti `expect` startup** jadi error eksplisit (`build_client`
   mengembalikan `Result`); `#![forbid(unsafe_code)]` aktif di `lib.rs`.
10. ✅ **Otomasi** (change `automation-ci-docker`): Dockerfile multi-stage
    (non-root), CI (fmt, clippy `-D warnings`, test `--locked`, bench
    compile-check, `cargo audit`, `cargo deny`, gitleaks, Docker+smoke),
    `rust-toolchain.toml` terpin, benchmark criterion awal
    (`gateway/benches/proxy_bench.rs`) + load smoke (`tools/smoke/`).
    Catatan: build image Docker tidak terverifikasi lokal (daemon tidak
    berjalan di mesin dev) — diverifikasi job CI `docker`.

## Tahap 2 — Endpoint OpenAI-compatible tambahan ✅ SELESAI 2026-12-05

Tanpa provider adapter baru — hanya memperluas permukaan dialek yang sama.
Audit akhir: 53 unit + 43 e2e hijau, clippy/fmt/release bersih.

- ✅ `POST /v1/embeddings` (change `embeddings-endpoint`).
- ✅ `POST /v1/completions` legacy (change `completions-endpoint`,
  streaming-capable, tanpa injeksi).
- ✅ `POST /v1/responses` (change `responses-endpoint`, streaming-capable,
  rewrite juga `response.model`, tanpa injeksi).
- ✅ `POST /v1/moderations` (change `moderations-endpoint`, model opsional,
  tanpa injeksi/streaming).
- Semua: auth sama, pool sama, relay JSON sama,
  **tanpa** prompt injection. Masing-masing satu change kecil + e2e.

## Tahap 3 — Konsep deployment & strategi routing ✅ SELESAI 2026-12-05

Audit akhir: 60 unit + 48 e2e (+live opt-in skip) hijau, clippy/fmt/release
bersih, audit 0 kerentanan, deny ok, smoke lulus. Tiga change:
`deployment-foundation`, `deployment-selection`, `deployment-resilience`.

Prasyarat desain: perkenalkan `Deployment` (alias → banyak deployment dengan
`base_url`/provider/weight per deployment), lalu secara berurutan:

- ✅ ADR-0007 deployment & routing (merevisi ADR-0002 sebagian, memperluas ADR-0003).
- ✅ Fondasi deployment (change `deployment-foundation`): skema config,
  resolusi alias→deployments, pool per deployment, fallback urutan-daftar;
  config lama berperilaku identik.

- ✅ model group + fallback chain antar-deployment (change
  `deployment-selection`): strategi per alias `weighted` (default),
  `round_robin`, `priority`; `least_busy`/`lowest_latency` terdaftar dan
  berperilaku `weighted` sampai metrik Tahap 4. Semua health-aware
  (deployment eligible = punya key available).
- ✅ circuit breaker per deployment + timeout per deployment
  (change `deployment-resilience`): gagal beruntun membuka sirkuit
  `open_secs`; timeout per-request dari override deployment.
  **Batas yang dinyatakan**: TTFT/idle stream timeout belum ada
  (butuh deadline level-stream); `connect_timeout_secs` per deployment
  diterima config tetapi setup koneksi tetap milik client bersama.
- Syarat terpenuhi: ADR-0007; strategi tidak ditambal di
  `pool.select` (lapisan pemilih deployment terpisah). **Tahap 3 selesai.**

## Tahap 4 — P1 fondasi (satu capability per change, urutan tetap) ✅ SELESAI 2026-12-05

Audit akhir: 77 unit + 60 e2e (+live opt-in skip) hijau, clippy/fmt/release
bersih, audit 0 kerentanan, deny ok, smoke lulus. Sembilan change:
`virtual-keys`, `rate-limiting`, `usage-store-budget`, `metrics-ready`,
`admin-api`, `response-cache`, `guardrails`, `telemetry-webhook`,
`tenancy-rbac`. Batas yang dinyatakan: store in-memory (persistensi
menyusul), `least_busy`/`lowest_latency` = weighted sampai metrik nyata,
SSO/isolasi per-org belum ada.

1. ✅ Virtual key per-klien (change `virtual-keys`): hash SHA-256 / `env:`
   di config (store dinamis menyusul Admin API poin 5), expiry, allowlist
   model untuk request dan `GET /v1/models`; gateway key lama tetap master.
2. ✅ Rate limiting per klien (change `rate-limiting`): token bucket
   RPM/TPM + concurrency per identitas, header `x-ratelimit-*` dan
   `Retry-After` pada penolakan 429.
3. ✅ Usage store + tabel harga + biaya + budget (change
   `usage-store-budget`): agregat in-memory per (klien, alias, model),
   harga micro-USD per 1k di `[pricing]`, budget kumulatif per identitas
   ditegakkan 429 `budget_exceeded`. Persistensi menyusul Admin API.
4. ✅ Metrics Prometheus (`/metrics`) + `/ready` (change
   `metrics-ready`): counter/token/biaya dari usage store, gauge pool &
   circuit; `/ready` berbasis deployment eligible (vs `/healthz` liveness).
   Request ID sudah ada sejak change `request-id-logging`.
5. ✅ Admin API (change `admin-api`): `/_admin/v1/*` master-only —
   CRUD client keys (token sekali tampil, hash-only tersimpan),
   pricing, usage snapshot, audit ring, OpenAPI JSON. Mutasi lewat
   swap tervalidasi; memory-only (dinyatakan).
6. ✅ Cache exact-match (change `response-cache`): memori, TTL + batas
   entri, hanya non-streaming 2xx; header `x-cache`. Redis/cluster menyusul
   Tahap 6 — hanya untuk request deterministik.
7. ✅ Guardrails bertahap (change `guardrails`): IP allowlist per client
   key (alamat koneksi asli), security headers semua respons, scrubbing
   terpusat; batas per key sudah di ADR-0008. PII/injection/moderation
   **dinyatakan belum** (butuh model eksternal — bukan regex pura-pura).
8. ✅ OpenTelemetry langkah pertama (change `telemetry-webhook`): exporter
   webhook generik antrean-terbatas untuk record usage; format OTLP dan
   vendor (Langfuse/dll) menyusul bila dibutuhkan.
9. ✅ Fondasi tenancy & peran (change `tenancy-rbac`): label `org`/`team`
   dan peran `admin`/`member`/`viewer` per client key menegakkan Admin
   API. **Batas yang dinyatakan**: SSO/OIDC penuh dan isolasi data
   per-org belum ada (butuh IdP operator; titik integrasinya adalah
   `authenticate`). **Tahap 4 selesai.**

## Tahap 5 — Provider adapter (butuh ADR revisi) ✅ SELESAI 2026-12-05

Audit akhir: 83 unit + 67 e2e + 6 golden anthropic + 1 golden azure +
6 golden gemini + 4 golden bedrock (+live opt-in skip) hijau;
clippy/fmt/release bersih, bench terkompilasi, `cargo audit` 0
kerentanan (1 warning `instant` tak terawat via Criterion — sudah
diizinkan), `cargo deny` ok, smoke binary lulus (load kecil 0 error).
Lima change: `anthropic-adapter`, `anthropic-streaming`,
`azure-adapter`, `gemini-adapter`, `bedrock-adapter` — di atas
fondasi trait `Provider` (ADR-0009) + `StreamTranslatorTrait`.

Trait `Provider` + registry + golden-file tests per format. Urutan masuk:
Anthropic (`POST /v1/messages` + translasi stream) → Azure OpenAI → Gemini →
Bedrock (SigV4). Baru setelah Anthropic live: contract test SDK resmi.

- ✅ ADR-0009 (revisi terbatas ADR-0002) + fondasi trait `Provider`.
- ✅ 5a Anthropic non-streaming (`anthropic-adapter`): translasi chat dua
  arah + native `/v1/messages` passthrough, golden tests; streaming ke
  Anthropic ditolak eksplisit 400 (diangkat di 5b).
- ✅ 5b Streaming Anthropic (`anthropic-streaming`): event Messages →
  chunk OpenAI di relay SSE (thinking dibuang di permukaan OpenAI,
  verbatim di native), golden stream + e2e SSE. Audit: 77 unit + 63 e2e
  + 6 golden hijau, clippy/fmt/release bersih.
- ✅ 5c Azure OpenAI (`azure-adapter`): URL deployment-scoped +
  `api-version`, auth `api-key`, body verbatim, streaming passthrough;
  golden URL + e2e. Audit: 78 unit + 64 e2e + 6 golden + 1 golden-azure
  hijau, clippy/fmt/release bersih.
- ✅ 5d Gemini (`gemini-adapter`): translasi `generateContent` dua arah
  + streaming, trait `StreamTranslatorTrait` generik (relay menutup
  `[DONE]`), golden + e2e; part `thought` dibuang. Audit: 78 unit +
  65 e2e + 6 golden anthropic + 1 golden azure + 6 golden gemini
  hijau, clippy/fmt/release bersih.
- ✅ 5e Bedrock (`bedrock-adapter`): translasi Converse + penandatanganan
  SigV4 lokal (tanpa AWS SDK; vektor AWS terverifikasi), pool key
  `ak:sk` (salah format → 503), **streaming ditolak** (framing
  event-stream biner menyusul). Audit: 83 unit + 67 e2e + 17 golden
  hijau, clippy/fmt/release bersih.
- ✅ Gerbang akhir Tahap 5: audit 0 kerentanan, deny ok, smoke lulus.
  **Tahap 5 selesai.** Batas yang dinyatakan: tools/multimodal belum
  diterjemahkan adapter mana pun (ditolak eksplisit per part), Bedrock
  streaming framing biner belum, endpoint non-chat per provider
  mengikuti pola yang sama tanpa validasi pasangan khusus.

## Tahap 6 — P2 selektif

Hanya yang terbukti dibutuhkan: mode cluster (Redis pub/sub untuk cooldown/
budget/config), semantic cache, traffic splitting/shadow, MCP gateway,
Realtime WebSocket, Helm chart. Sisanya (hedging, smart routing, plugin WASM,
prompt management) tetap di daftar sampai ada kebutuhan nyata.

Dimulai dari batas-batas yang dinyatakan eksplisit di tahap sebelumnya:

- ✅ 6a Streaming Bedrock (`bedrock-streaming`): codec framing
  event-stream (CRC32 IEEE, vektor independen) + translator Converse
  stream + relay mode framed (chunk exception = terminal tanpa
  `[DONE]`); golden + e2e dengan framing asli terpotong acak. Audit:
  90 unit + 68 e2e + golden hijau, clippy/fmt/release bersih.
- ✅ 6b Strategi metrik nyata (`selection-metrics`): `least_busy`
  (attempt in-flight) dan `lowest_latency` (EMA latensi) kini
  bermakna, guard RAII per attempt (stream memegang guard sampai
  relay selesai), gauge `/metrics` baru; e2e membuktikan penghindaran
  deployment sibuk & preferensi deployment cepat. Audit: 92 unit +
  70 e2e + golden hijau, clippy/fmt/release bersih.
- ✅ 6c Timeout TTFT/idle stream (`stream-timeouts`): dua knob
  `[upstream]` (default 0 = mati), deadline dinamis di loop tunggu
  relay (heartbeat tetap di bawah ambang), pelanggaran → event error
  terminal tanpa `[DONE]`/usage. Audit: 92 unit + 73 e2e + golden
  hijau, clippy/fmt/release bersih.
- **Batas tersisa yang dinyatakan**: tools/multimodal belum
  diterjemahkan adapter; timeout TTFT/idle masih global (bukan per
  deployment); persistensi store in-memory. Item Tahap 6 selebihnya
  (cluster, semantic cache, MCP, Realtime, Helm) hanya bila
  kebutuhan nyata muncul.

## Tahap 7 — Profil provider/model/alias + cache semantik + Realtime + share ✅ SELESAI 2026-12-06

Keputusan operator 2026-12-06: semantic cache **hanya per-client**;
Realtime & embedding fase pertama **OpenAI-compatible saja**
(`{base_url}/v1`); share **persisten melewati restart**.

- ✅ 7a Profil Provider/Model/Alias (`provider-model-alias`, ADR-0010):
  satu provider/`base_url` banyak API key (pool bersama per profil),
  satu model banyak alias, rantai override Global < Provider <
  Model < Alias < Deployment; pemilihan key least-in-flight di antara
  yang sehat. Audit: 94 unit + 74 e2e + golden hijau, clippy/fmt/
  release bersih. (Satu kegagalan e2e timing sekali jalan saat
  verifikasi; tidak berulang pada dua run berikutnya.)
- ✅ 7b Override per-alias lanjutan + auto-compact
  (`alias-overrides-compact`): injeksi per-alias (flag + prompt
  khusus) menang atas tabel lama; guardrail akses/parameter
  (allowlist klien, switch streaming/tools, defaults & maximums
  sampling); limit konteks efektif = minimum rantai; auto-compact
  deterministik (system + pertama + N terakhir, pasangan tool
  utuh) sebelum 413. Audit: 96 unit + 75 e2e + golden hijau,
  clippy/fmt/release bersih.
- ✅ 7c Semantic cache per-client (`semantic-cache`): cosine ≥
  ambang alias (default 0.95) atas partisi (identitas, alias),
  embedding via deployment OpenAI-compatible `{base_url}/v1/embeddings`,
  TTL per alias; hanya chat non-streaming teks, kegagalan embedding
  selalu jatuh ke jalur normal. Audit: 99 unit + 76 e2e + golden
  hijau, clippy/fmt/release bersih. (Dua insiden lingkungan saat
  verifikasi, bukan regresi: ICE rustc pada cache incremental
  `golden_azure` — dibersihkan targetnya; satu kegagalan e2e timing
  sekali jalan, tidak berulang. Bug nyata yang ditemukan test:
  eviction semantik membuang entri terbaru, diperbaiki ke tertua.)
- ✅ 7d Realtime WebSocket (`realtime-proxy`): proxy transparan dua
  arah ke deployment OpenAI-compatible pertama (`{base_url}/v1/realtime`),
  satu key per sesi, usage dari `response.done`; dialek lain ditolak
  400. Audit: 101 unit + 79 e2e + golden hijau, clippy/fmt/release
  bersih.
- ✅ 7e Share persisten (`persistent-share`): store file JSON
  atomik di `[share].data_dir` (default `./shares`), snapshot
  immutable bebas-secret, hanya Admin yang membuat/mencabut,
  halaman `/share/{id}` read-only (HTML/JSON), survive restart.
  Audit: 104 unit + 80 e2e + golden hijau, clippy/fmt/release
  bersih.
- ✅ Gerbang akhir Tahap 7: 104 unit + 80 e2e + 19 golden (6 anthropic
  + 1 azure + 6 gemini + 4 bedrock, +live opt-in skip) hijau;
  clippy/fmt/release/bench bersih, `cargo audit` 0 kerentanan,
  `cargo deny` ok, smoke lulus. **Tahap 7 selesai.** Batas yang
  dinyatakan: semantic cache hanya per-client & OpenAI-compatible;
  Realtime hanya passthrough OpenAI-compatible; share file-store
  per-instance (cluster menyusul); import bundle & multi-instance
  belum ada.

## Frontend nyata (pasca-Tahap 7)

- ✅ Git checkpoint: repository diinisialisasi, commit `13f83b0`
  ("Gatewhy: AI gateway Tahap 0-7 tuntas") + tag `v0.1.0`;
  `.gitignore` melindungi `config.toml`, `shares/`, `target/`, dan
  state tooling agen sebelum commit pertama.
- ✅ Konsol web Papan Pool (`web-console`): halaman statis
  ter-embed di binary (`gateway/web/index.html`, tema Ikeda yang
  sama), data hidup dari `/metrics` + `/healthz`, refresh 5 dtk,
  keadaan tak-terjangkau dinyatakan jujur. Audit: 104 unit + 81 e2e
  + golden hijau, clippy/fmt/release/smoke bersih.
- ✅ Halaman frontend lanjutan (`web-pages`): `/pool` (client keys
  baca+tulis asli lewat Admin API; token hanya di memori tab,
  `token_once` ditampilkan sekali), `/model`, `/log`, `/settings`,
  `/providers`, `/providers/detail`, `/deployments`, `/profiles`,
  `/semantic`, `/realtime`, `/share` — satu file per halaman di
  `gateway/web/`, stylesheet+script bersama disajikan dari
  `/assets/console.css|js`, data hanya dari endpoint yang sudah
  ada (tidak ada yang dikarang). Audit: 104 unit + 82 e2e + golden
  hijau, clippy/fmt/release bersih, semua route terverifikasi HTTP
  dari binary berjalan, screenshot Pool via server sungguhan bersih.

- ✅ Login konsol + share publik (`console-login`): semua halaman
  konsol di balik sesi cookie HttpOnly 24 jam (login memakai token
  gateway yang sudah ada; sesi tidak pernah menjadi kredensial
  API); `GET /share/{id}` publik tanpa auth (snapshot bebas-secret,
  id = capability). Audit: 104 unit + 83 e2e + golden hijau,
  clippy/fmt/release/smoke bersih.

- ✅ Multi-model alias (`multi-model-alias`): satu alias dapat
  menunjuk daftar profil model dari provider/dialek berbeda
  (`model_profiles = ["gpt-x", "claude-y"]`) — satu deployment
  sintetis per profil, fallback lintas dialek, respons selalu
  bentuk OpenAI dengan nama alias. Halaman Model menampilkan
  komposisi multi-model dari agregat metrics. Audit: 105 unit +
  84 e2e + golden hijau, clippy/fmt/release bersih. (Smoke load
  sesekali melaporkan 1–2 error koneksi sesaat pada harness-nya
  sendiri — berubah antar-run pada binary yang sama, sudah ada
  sebelum change ini; bukan regresi jalur request.)

## Non-goals roadmap

- Tidak ada "tahap 1.5 diam-diam": fitur P1 tidak diselipkan ke change P0-remain.
- Tidak ada rewrite ke workspace multi-crate sebelum provider adapter dibuka.
- Tidak ada dashboard sebelum Admin API + usage store ada (API dulu, UI kemudian).
