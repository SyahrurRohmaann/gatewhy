# 03 — Arsitektur

## Bentuk sistem

```
klien (SDK OpenAI / curl)
  │  Authorization: Bearer <gateway-key>
  ▼
┌────────────────────────────── gateway (1 proses Rust) ──────────────────────────────┐
│  axum Router ── RequestBodyLimitLayer (config.server.body_limit_mb, default 16 MiB) │
│  route_request ─► ChatProxy::route (dispatch per path)                              │
│    ├── /v1/chat/completions ─► auth → parse+validasi → alias → retry loop           │
│    ├── /v1/models             ─► auth → daftar alias                                │
│    └── /healthz               ─► 200 "ok" (tanpa auth)                              │
│  PromptEngine   : upstream_body() — rewrite model + (opsional) inject system prompt │
│  PoolState      : weighted-random select, report(Success|RateLimited|AuthFailed)   │
│  AppConfig      : RwLock<Config> + PoolState — hot-swappable                        │
│  health::spawn  : ticker ─► pool.probe()                                            │
│  config watcher : notify ─► load ulang ─► validasi ─► swap (atau tolak, log error)  │
└──────────────────────────────────────────────┬───────────────────────────────────────┘
                                               │ reqwest (rustls), Bearer <pool key>
                                               │ [upstream.proxy opsional: http/https/socks5]
                                               ▼
                              upstream OpenAI-compatible (satu base_url)
```

## Modul (`gateway/src/`)

| File | Tanggung jawab | Catatan kunci |
|---|---|---|
| `main.rs` (58 baris) | Entrypoint tokio: init tracing, load config (argumen = path, default `config.toml`), bangun `reqwest::Client`, spawn watcher + health probe, `axum::serve` | Belum ada `with_graceful_shutdown` (P0-remain) |
| `lib.rs` | `build_router` + `build_client` | Router memasang semua route ke satu handler `route_request` |
| `config.rs` | Struct TOML, `load` + `validate`, `AppConfig` (RwLock + pool), `spawn_watcher` | Validasi sebelum swap; reload rusak = pertahankan lama |
| `pool.rs` | `PoolState` (DashMap), `KeyEntry`, `select`, `report`, `probe`, `snapshot_stats` | Tidak ada kunci yang dipegang lintas `.await` |
| `prompt.rs` | `PromptEngine::upstream_body`, `rewrite_body_model`, `merge_prompt` | Transformasi body murni (pure function) — mudah di-test |
| `proxy.rs` | `ChatProxy`: auth, retry loop, forward, `relay_json`, `relay_stream`/`rewrite_sse`, `passthrough_error`, `preserve_headers` | Jantung jalur request; lihat 04/07/08 |
| `health.rs` | Background ticker → `pool.probe()` | Hanya menghidupkan kembali key yang jendelanya lewat |
| `state.rs` | `SharedState { config: Arc<AppConfig>, client }` | Di-clone murah ke semua handler/task |
| `util.rs` | `key_hash` = SHA-256(key)[..16 hex] | Plaintext tidak pernah jadi kunci map |

## Alur satu request chat

1. `route_request` membuat `ChatProxy`, dispatch berdasarkan path.
2. `chat_completions`: cek `Authorization` terhadap `Bearer {gateway_key}` —
   gagal → 401 `invalid gateway key`, upstream tidak dihubungi.
3. Baca body utuh (cap 16 MiB hardcode di handler **dan** `RequestBodyLimitLayer`
   dari config — keduanya harus sinkron, lihat 06), parse JSON, wajib
   `messages: array` → selain itu 400.
4. `PromptEngine::upstream_body`: resolve alias (`model` tidak dikenal → 400
   `unknown model alias`), rewrite `model` ke nama upstream, dan bila alias
   ter-flag inject + prompt non-kosong → sisipkan system message operator.
5. Loop attempt (maks `1 + upstream.max_retries`):
   - `pool.select` weighted-random dari key yang available. Kosong →
     permukaan error upstream terakhir bila ada (429/401/402/403 dengan body
     aslinya), selain itu 503 `no healthy key available`.
   - `forward`: POST `{base_url}/v1/chat/completions` dengan pool key terpilih.
   - Klasifikasi status → `Success | RateLimited | AuthFailed | Retryable | FailFast`
     → `pool.report(...)` → lanjut loop / return. Detail di
     [07-routing-resilience.md](07-routing-resilience.md).
6. Sukses non-stream → `relay_json` (rewrite `model` kembali ke alias).
   Sukses stream → `relay_stream` → `rewrite_sse` (rewrite per baris `data:`).

## Keputusan arsitektur (ringkas, detail di ADR)

| # | Keputusan | Konsekuensi |
|---|---|---|
| ADR-0001 | Satu binary crate, modul flat — bukan workspace multi-crate | Tambah modul dulu, pecah crate hanya bila seam multi-provider dibuka |
| ADR-0002 | Hanya dialek OpenAI ke upstream; tanpa translasi format | "Provider baru" = `base_url` + alias baru. Anthropic/Gemini/Azure/Bedrock butuh ADR revisi |
| ADR-0003 | Pool key berbasis `DashMap` + snapshot select/report | Tidak ada lock lintas network call; trade-off: snapshot Vec per request (pool kecil, diabaikan) |
| ADR-0004 | Hot reload via file watcher + validasi-sebelum-swap | Restart tidak pernah dibutuhkan untuk config; reload rusak tidak menjatuhkan proses |
| ADR-0005 | SSE di-relay per baris dengan rewrite `model` saja | Chunk malformed diteruskan apa adanya; streaming tidak pernah rusak karena transformasi |

## Seam untuk ekstensi (di mana fitur P1/P2 akan masuk)

Dokumen ini sengaja menandai seam-nya supaya implementasi berikutnya tidak
mengarang arsitektur baru di tengah jalan:

| Fitur masa depan | Seam yang benar | Yang dilarang |
|---|---|---|
| Virtual key per-klien | Perluas `valid_auth` (sekarang verifikasi hash constant-time satu gateway key, ADR-0006) menjadi lookup hash → `ClientKey { allowed_models, expiry, ... }`; pool tetap soal upstream key | Menambal allowlist sebagai `if` berantai di handler |
| Multi-provider/adapter | Modul baru `provider/` + trait `Provider` (build request, parse response/stream); `proxy` hanya memanggil trait | Translasi format inline di `proxy.rs` |
| Deployment/group + strategi LB | Perluas `KeyEntry` → `Deployment { upstream_model, base_url, provider, weight, ... }`; `select` menerima strategi | Menggandakan pool per provider |
| Embeddings/completions/responses | Handler baru di `proxy.rs` memakai ulang auth + pool + relay; tanpa prompt injection | Memperluas `PromptEngine` ke endpoint non-chat |
| Metrics/usage | Instrumentation di titik keluar `forward`/`relay_*` (satu tempat mencatat status+latency+usage) | Logging tersebar di tiap cabang error |
| Rate limiting per klien | Layer/middleware sebelum `chat_completions`, keyed by virtual key | Memakai cooldown pool sebagai rate limiter klien (semantik beda) |

## Invariant yang tidak boleh dilanggar

1. Tidak ada `Mutex`/`RwLock` guard yang hidup melewati `.await` panggilan upstream.
2. Plaintext pool key tidak pernah masuk `tracing`, `println!`, respons, atau metrik label.
3. `Authorization` klien tidak pernah diteruskan ke upstream (upstream menerima pool key).
4. Header hop-by-hop (`transfer-encoding`, `connection`, `content-length`) tidak diteruskan mentah.
5. Sekali byte stream pertama terkirim ke klien, request tidak pernah di-retry.
6. Config baru hanya aktif setelah `validate()` lolos; config lama tidak pernah hilang sebelum itu.
