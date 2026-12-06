# Proposal

## Why

Satu aplikasi membutuhkan akses ke beberapa API key LLM sekaligus — untuk mem-bypass rate limit per key, memakai banyak akun/kuota, dan memaksakan *system prompt* tambahan milik operator ke setiap request tanpa mengubah kode klien. Solusi saat ini manual: key di-hardcode, rate limit 429 menghentikan alur, dan tidak ada satu titik yang memastikan prompt tambahan selalu masuk. Sebuah gateway Rust yang menengahi klien ↔ upstream OpenAI-compatible memecahkan ketiganya dalam satu binary kecil ber-memory footprint rendah.

## What Changes

- **Gateway reverse proxy** (binary Rust, axum) yang menerima `POST /v1/chat/completions` dan `GET /v1/models` dari klien, lalu meneruskan ke upstream OpenAI-compatible (default `https://api.openai.com`).
- **Key pool dengan weighted-random selection + failover**: tiap key punya bobot; key yang kena 429 masuk cooldown exponensial (60s→120s→240s→300s cap); key 401/403/402 di-retire lama (30 menit, reset saat sukses); 5xx/timeout trigger retry; 400/404/422 fail-fast tanpa rotate.
- **Key health probing background task**: memindai key yang di-cooldown/retired dan mengembalikannya ke pool setelah interval.
- **Prompt injection otomatis**: system prompt operator (dari config) di-merge (append) ke `messages[0].role=system` yang sudah ada, atau disisipkan sebagai system message baru bila tidak ada — berlaku untuk semua request, streaming maupun tidak.
- **SSE passthrough**: respons `stream:true` diteruskan byte-level tanpa deserialisasi ulang.
- **Auth internal gateway**: klien harus mengirim `Authorization: Bearer <gateway-key>` (berbeda dari key upstream).
- **Config TOML**: kumpulan key pool, bobot, upstream base URL, prompt tambahan, gateway key, interval health probe. Bisa dimuat ulang (hot-reload) tanpa restart.

## Capabilities

### New Capabilities

- `key-pool`: Menyimpan kumpulan API key dengan bobot, memilih key untuk setiap request (weighted-random), melacak kesehatan key (cooldown 429, retire 401/403, probe pemulihan), dan menyediakan failover terbatas per request. Ini behavior sistem yang durable dan bakal dipakai maintenance (tambah/hapus key, ubah bobot).
- `prompt-injection`: Menjamin prompt tambahan operator selalu hadir di setiap request upstream — merge ke system message yang ada, ignore untuk path non-chat. Punya aturan kapan injeksi berlaku dan bagaimana interaksinya dengan isi request klien.
- `proxy-routing`: Menangani siklus hidup HTTP reverse proxy OpenAI-compatible — auth klien, body rewrite yang aman, forwarding streaming (SSE) dan non-streaming, pelestarian status/header upstream, dan endpoint health (`/healthz`). Ini mencakup permukaan komunikasi gateway.
- `config`: Memuat dan memvalidasi konfigurasi runtime gateway (pool, bobot, upstream, prompt tambahan, auth tokject) dari file TOML, termasuk reload hangat dan deteksi error konfigurasi.

### Modified Capabilities

- (tidak ada — proyek baru, belum ada spec existing)

## Impact

- **Kode baru**: workspace/single crate Rust (`gateway/`) berisi modul `main`, `config`, `pool`, `proxy`, `prompt`, `health`. Tidak ada file existing yang disentuh — direktori proyek kosong (greenfield).
- **API baru**: permukaan HTTP gateway — `POST /v1/chat/completions`, `GET /v1/models`, `GET /healthz`, plus `Authorization` gateway-key.
- **Dependensi**: `axum`, `tokio`, `reqwest`, `serde`/`serde_json`, `toml`, `tracing` + `tracing-subscriber`, `tokio-util`, `dashmap`, `rustls` (via reqwest). Dev: `tower-http` untuk test body limit, `http-body-util`.
- **Sistem terdampak**: tidak ada sistem lain. Klien yang sebelumnya memanggil OpenAI langsung kini mengarahkan base URL ke gateway dan memakai gateway-key.
- **Batasan scope (minimal)**: tanpa dashboard admin, tanpa SQLite logging, tanpa rate limiting per tenant (hanya per-key cooldown), tanpa terjemahan wire-format multi-provider.
