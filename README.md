# Gatewhy — AI Gateway (Rust)

Gateway reverse-proxy ringan untuk API LLM **OpenAI-compatible**: satu binary
Rust (axum + tokio + reqwest/rustls) di depan upstream mana pun yang berbicara
dialek OpenAI (`POST /v1/chat/completions`, `GET /v1/models`).

Gateway ini yang mengurus hal-hal yang tidak seharusnya ditangani setiap
klien:

- **Key pool** — banyak upstream API key dengan bobot, cooldown eksponensial
  saat 429, retire panjang saat 401/402/403, dan failover di dalam satu request.
- **Model alias** — klien memakai nama alias (`DeepSeek-Uncen`); gateway yang
  menerjemahkan ke nama model upstream (`deepseek-ai/DeepSeek-V4-Flash-0731`)
  dan menulisnya kembali di respons.
- **Prompt injection per-model** — system prompt operator dapat disuntikkan
  sebagai system message di index 0, hanya untuk alias yang ditandai, tanpa
  mengubah kode klien.
- **Hot reload config TOML** — edit file, gateway memakai config baru tanpa
  restart; config rusak ditolak dan config lama terus melayani.

## Status implementasi (jujur)

| Area | Status |
|---|---|
| `POST /v1/chat/completions` (stream + non-stream), `GET /v1/models`, `GET /healthz` | ✅ Ada |
| Key pool weighted-random + cooldown 429 + retire 401/402/403 + retry 5xx | ✅ Ada |
| Model alias dua arah (request + response + SSE) | ✅ Ada |
| Prompt injection per-alias (insert di index 0) | ✅ Ada (lihat catatan drift di [docs/05-prompt-injection.md](docs/05-prompt-injection.md)) |
| Passthrough field tak dikenal (forward-compatible) | ✅ Ada (body di-clone `serde_json::Value`, bukan struct ketat) |
| Format error OpenAI-style | ✅ Ada — envelope penuh `{message,type,code,param}` untuk error gateway; body upstream diteruskan apa adanya |
| Backoff + jitter antar-retry, hormati `Retry-After` | ✅ Ada — cooldown 429 = `min(max(tangga, hint), max_cooldown_secs)`; jeda penuh-jitter antar-attempt (lihat [docs/07-routing-resilience.md](docs/07-routing-resilience.md)) |
| Usage dasar (include_usage + record `tracing`) | ✅ Ada — event `completion.usage` per request selesai, plus usage store + harga + budget (Tahap 4) |
| Request ID (`X-Request-Id` terima/generate/propagate) + log JSON opsional | ✅ Ada — `GATEWAY_LOG_FORMAT=json` untuk output mesin |
| `/v1/embeddings`, `/v1/completions`, `/v1/messages` (native Anthropic), `/v1/responses`, `/v1/moderations` | ✅ Ada (Tahap 2 + 5) |
| Provider adapter multi-format (ADR-0009) | ✅ Ada (Tahap 5 + 6a): Anthropic (streaming), Azure, Gemini (streaming), Bedrock (SigV4 + streaming framing biner) |
| Profil provider/model/alias (ADR-0010) | ✅ Ada (Tahap 7a): satu `base_url` banyak API key (pool bersama per profil), satu model banyak alias, rantai override Global < Provider < Model < Alias < Deployment; pemilihan key least-in-flight di antara yang sehat |
| Override operasional per-alias + auto-compact | ✅ Ada (Tahap 7b): injeksi/prompt khusus alias, allowlist klien per alias, batas & default parameter sampling, switch streaming/tools, limit konteks efektif (minimum rantai) dengan pemadatan deterministik sebelum 413 |
| Semantic cache per-client | ✅ Ada (Tahap 7c): cosine ≥ ambang alias atas partisi (identitas, alias), embedding via deployment OpenAI-compatible `{base_url}/v1/embeddings`; hanya chat non-streaming teks, kegagalan embedding selalu jatuh ke jalur normal |
| Realtime WebSocket proxy | ✅ Ada (Tahap 7d): `GET /v1/realtime?model=<alias>`, proxy transparan OpenAI-compatible, satu key per sesi, usage dari `response.done` |
| Share persisten (Admin) | ✅ Ada (Tahap 7e): `POST /_admin/v1/shares` (Admin saja), snapshot bebas-secret di `[share].data_dir`, `GET /share/{id}` read-only yang survive restart |
| Virtual key per-klien (hash, expiry, allowlist model), RBAC, Admin API | ✅ Ada (Tahap 4; store in-memory — persistensi menyusul) |
| Rate limiting per key/tenant, budget/biaya, cache, guardrails | ✅ Ada (Tahap 4) |
| Metrics Prometheus, `/ready`, telemetry webhook, usage store | ✅ Ada (Tahap 4) |
| Dockerfile, CI (fmt/clippy/test/audit/deny/gitleaks) | ✅ Ada — `Dockerfile` multi-stage, `.github/workflows/ci.yml`, `deny.toml`; smoke di `tools/smoke/` (lihat [docs/10-testing-quality.md](docs/10-testing-quality.md)) |

Baris "❌ Belum" bukan kegagalan — itu batas scope yang disengaja. Daftar
lengkap per item brief ada di [docs/02-requirements.md](docs/02-requirements.md),
dan urutan pengerjaannya di [docs/11-roadmap.md](docs/11-roadmap.md).

## Menjalankan

```powershell
# dari root repo (folder yang berisi config.toml)
cargo run --manifest-path gateway/Cargo.toml -- config.toml
cargo test --manifest-path gateway/Cargo.toml
```

Config mengikuti [.config-example.toml](config.example.toml) (salin ke
`config.toml`, jangan commit secret asli — `config.toml` sudah di-`.gitignore`).

```bash
curl http://127.0.0.1:8080/v1/models -H "Authorization: Bearer <gateway-key>"
curl http://127.0.0.1:8080/v1/chat/completions \
  -H "Authorization: Bearer <gateway-key>" -H "Content-Type: application/json" \
  -d '{"model":"<alias>","messages":[{"role":"user","content":"hi"}]}'
```

## Dokumentasi

Semua patokan implementasi ada di [`docs/`](docs/):

| Dokumen | Isi |
|---|---|
| [01-overview.md](docs/01-overview.md) | Tujuan, prinsip, di luar scope |
| [02-requirements.md](docs/02-requirements.md) | Brief P0/P1/P2/NFR/edge-case yang dipetakan ke stack ini, per item: status + di mana di kode |
| [03-architecture.md](docs/03-architecture.md) | Modul, alur request, keputusan kunci, seam untuk ekstensi |
| [04-api-contract.md](docs/04-api-contract.md) | Kontrak endpoint, auth, error, header |
| [05-prompt-injection.md](docs/05-prompt-injection.md) | Semantik injeksi prompt operator + catatan drift spec |
| [06-config.md](docs/06-config.md) | Referensi `config.toml`, validasi, hot reload |
| [07-routing-resilience.md](docs/07-routing-resilience.md) | Key pool, retry/failover, cooldown/retire, batasan saat ini |
| [08-streaming.md](docs/08-streaming.md) | SSE passthrough dua tahap, rewrite `model`, aturan wajib |
| [09-security.md](docs/09-security.md) | Model ancaman, auth, secret handling, aturan keras |
| [10-testing-quality.md](docs/10-testing-quality.md) | Strategi test, perintah, gerbang kualitas |
| [11-roadmap.md](docs/11-roadmap.md) | P0-remain → P1 → P2, berurutan dan terikat syarat |
| [12-edge-cases.md](docs/12-edge-cases.md) | Edge case brief → keputusan/status di gateway ini |
| [adr/](docs/adr/) | Architecture Decision Records |

Spesifikasi formal (SRS dengan skenario WHEN/THEN) tetap di `openspec/specs/`
(`config`, `key-pool`, `prompt-injection`, `proxy-routing`). Docs naratif ini
merujuknya; bila keduanya berbeda, **spesifikasi OpenSpec yang menang** — dan
perbedaannya harus dicatat sebagai drift, bukan dibiarkan.

## Aturan main (anti-melenceng)

1. Perilaku request-path hanya berubah lewat OpenSpec change (proposal → spec
   delta → tasks → archive). Jangan ubah semantik tanpa spec.
2. Fitur baru P1/P2 masuk lewat roadmap [docs/11-roadmap.md](docs/11-roadmap.md)
   — satu capability per change, bukan sekaligus.
3. Secret tidak pernah masuk log, respons error, atau git.
