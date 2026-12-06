# 01 — Overview

## Apa ini

Gatewhy adalah gateway reverse-proxy HTTP untuk API LLM OpenAI-compatible.
Klien berbicara ke gateway dengan dialek OpenAI; gateway meneruskan ke satu
upstream terkonfigurasi (`[upstream].base_url`) sambil mengelola kumpulan
upstream API key, alias model, dan (opsional) system prompt operator.

Stack terkunci:

| Lapisan | Pilihan |
|---|---|
| Bahasa/runtime | Rust 2021, tokio |
| HTTP server | axum 0.8 |
| HTTP client | reqwest 0.12, rustls (tanpa OpenSSL) |
| Serialisasi | serde + serde_json, TOML (`toml` 0.8) |
| State konkurensi | `DashMap` (pool), `tokio::sync::RwLock` (config) |
| Logging | `tracing` + `tracing-subscriber` (`env-filter`) |
| Watcher config | `notify` 7 |
| Error tegas | `thiserror` |

Satu binary crate di `gateway/` (`main`, `config`, `pool`, `prompt`, `proxy`,
`health`, `state`, `util`). Tidak ada database, tidak ada Redis, tidak ada
workspace multi-crate. Mulai dari situ; pecah modul hanya saat seam benar-benar
dibutuhkan (multi-provider, lihat ADR-0002).

## Untuk siapa

- Operator yang memegang beberapa akun/kuota upstream dan ingin satu endpoint
  internal yang stabil di depan mereka (rotasi key saat throttle, bukan kode
  klien yang berubah).
- Aplikasi internal yang memakai nama model alias yang stabil sementara
  deployment upstream berganti.

## Prinsip desain

1. **Passthrough dulu, translasi belakangan.** Body request adalah
   `serde_json::Value`, bukan struct ketat. Field yang tidak dikenal gateway
   diteruskan apa adanya — forward-compatible dengan parameter baru upstream
   (mis. `reasoning`, `response_format`) tanpa perlu mengubah gateway.
2. **Tidak ada kunci yang dipegang lintas network call.** Seleksi key
   mengembalikan snapshot; hasil dilaporkan balik lewat `pool.report(...)`.
   Tidak ada head-of-line blocking di pool.
3. **Keputusan retry deterministik per status upstream.** 429 → cooldown +
   rotasi; 401/402/403 → retire + rotasi; 400/404/422 → fail-fast;
   5xx/timeout → retry. Lihat [07-routing-resilience.md](07-routing-resilience.md).
4. **Stream tidak pernah di-buffer penuh.** Chunk diteruskan segera; hanya
   field `model` yang ditulis ulang per baris `data:`.
5. **Config adalah satu-satunya sumber kebenaran runtime**, tervalidasi sebelum
   dipakai, dan reload yang rusak tidak pernah menjatuhkan proses.
6. **Secret diperlakukan sebagai tabu.** Plaintext key upstream hanya hidup di
   `KeyState.key` dan header `Authorization` ke upstream. Tidak ada jalur kode
   yang mencetaknya.

## Di luar scope (sengaja, bukan lupa)

Keputusan scope ini terkunci di proposal awal dan ADR. Menambahkannya butuh
change terpisah, bukan creep di tengah change yang sedang berjalan:

- Translasi wire-format multi-provider (Anthropic Messages, Gemini, Azure
  OpenAI, Bedrock). Gateway hanya berbicara dialek OpenAI ke upstream.
- Virtual API key per klien, hierarki org/team/user, RBAC, Admin API, dashboard.
- Rate limiting per tenant, budget/biaya, cache (exact/semantic), guardrails.
- Persistensi log request/respons, metrics export, tracing terdistribusi.
- Endpoint selain chat completions, models, healthz.

Alasan dan urutan masuknya tiap item di luar scope ada di
[11-roadmap.md](11-roadmap.md). Jangan mengimplementasikan setengah fitur dari
daftar itu "sekalian" — state setengah jadi di jalur request adalah sumber bug
paling mahal di gateway.

## Istilah

| Istilah | Arti |
|---|---|
| Gateway key | Token klien → gateway (`Authorization: Bearer ...`), dari `[auth].gateway_key`. Satu token untuk seluruh gateway saat ini. |
| Pool key / upstream key | Token gateway → upstream, entri `[[pool.keys]]`. |
| Alias | Nama model yang dilihat klien (`models.aliases` kunci kiri). |
| Upstream model | Nama model asli di deployment upstream (kunci kanan). |
| Injection flag | `[prompt.inject] "<alias>" = true` — alias ini menerima system prompt operator. |
| Cooldown | Jendela eksklusi key setelah 429 (60s → 120s → 240s → 300s). |
| Retire | Jendela eksklusi panjang (30 menit) setelah 401/402/403. |
