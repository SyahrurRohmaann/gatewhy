# 06 — Konfigurasi

Sumber kebenaran runtime: satu file TOML (default `config.toml` di working
directory; path lain lewat argumen pertama). Referensi: [config.example.toml](../config.example.toml).
Spec formal: `openspec/specs/config/spec.md`.

## Skema

### `[server]`

| Kunci | Default | Arti |
|---|---|---|
| `host` | `127.0.0.1` | Interface bind. Jangan `0.0.0.0` tanpa LB + auth yang kuat di depan |
| `port` | `8080` | Port dengar |
| `body_limit_mb` | `16` | Batas body request dalam MiB; satu-satunya sumber kebenaran, dibaca dari config aktif per request dan ikut berubah saat hot reload. Nilai `0` ditolak validasi. Body melewati batas → `413 body too large` sebelum upstream dihubungi |

### `[auth]`

| Kunci | Wajib | Arti |
|---|---|---|
| `gateway_key` | ✅ non-kosong | Master key (identitas `master`, akses semua model). Boleh plaintext lokal atau `env:GATEWAY_KEY`; verifikasi memakai hash SHA-256 constant-time (ADR-0006) |
| `client_keys` (array tabel `[[auth.client_keys]]`) | opsional | Virtual key per-klien: `{ name, key_hash? / key_env?, allowed_models?, expires_at?, rate_limit?, allowed_ips?, org?, team?, role? }` — tepat satu sumber kredensial. `allowed_models` membatasi alias yang boleh dipakai & terlihat di `GET /v1/models`; `expires_at` unix detik; `allowed_ips` = daftar IP/CIDR sumber yang diizinkan (alamat koneksi TCP asli, bukan header forwarded); `role` = `admin`/`member`/`viewer` menegakkan akses Admin API. Nama unik wajib |
| `rate_limit` (di `[auth]` untuk master, atau per client key) | opsional | `{ requests_per_minute?, tokens_per_minute?, max_concurrency? }` — token bucket per identitas (RPM dipotong saat request diterima, TPM dari usage aktual, concurrency semaphore per-identitas). Absen = tak terbatas. Penolakan: `429 rate_limit_exceeded` + `Retry-After` + `x-ratelimit-*` |

| `budget_usd_micro` (di `[auth]` master dan per client key) | opsional | Batas kumulatif biaya (micro-USD, sejak proses start) untuk identitas itu; tercapai/sama → `429 budget_exceeded` + header `x-budget-*` sebelum upstream. `0` ditolak |

### `[pricing]`

Map nama model upstream → `{ prompt_per_1k_micro_usd, completion_per_1k_micro_usd }`.
Biaya per request = `ceil(prompt/1000)×harga_prompt + ceil(completion/1000)×harga_completion`
(micro-USD integer). Model tanpa entri berharga 0 dan agregatnya ditandai
tak-terharga. Store usage bersifat in-memory (restart mengosongkan;
persistensi adalah keputusan Admin API Tahap 4 poin 5).

Membuat `key_hash` untuk token baru: hex SHA-256 dari token persisnya, contoh PowerShell:
`[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes("token-baru"))).ToLower()` — atau cara lain yang setara. Token aslinya hanya diberikan ke klien; yang disimpan config hanya hash-nya.

### `[upstream]`

| Kunci | Default | Arti |
|---|---|---|
| `base_url` | `https://api.openai.com` | Akar upstream; path `/v1/chat/completions` ditambahkan gateway |
| `connect_timeout_secs` | `10` | Timeout koneksi reqwest |
| `request_timeout_secs` | `120` | Timeout total per attempt (termasuk body streaming? reqwest `timeout` membatasi keseluruhan — request streaming panjang harus sadar batas ini) |
| `max_retries` | `2` | Jumlah retry tambahan; total attempt = `1 + max_retries` |
| `max_cooldown_secs` | `1800` | Langit-langit satu cooldown 429, termasuk saat `Retry-After` upstream lebih besar. Wajib `≥ 1` |
| `retry_backoff_base_ms` | `100` | Basis backoff antar-attempt: cap jeda = `base × 2^(attempts-1)` (jitter penuh). `≥ 1` |
| `retry_backoff_max_ms` | `2000` | Langit-langit cap jeda antar-attempt. Wajib `≥ retry_backoff_base_ms` |
| `stream_heartbeat_secs` | `15` | Interval diam upstream sebelum komentar SSE `: ping` disuntikkan ke respons streaming. Wajib `≥ 1` |
| `stream_ttft_timeout_secs` | `0` | Batas detik dari relay mulai sampai byte upstream pertama (6c); terlampaui → stream diakhiri event error terminal tanpa `[DONE]`/usage. `0` = mati (perilaku lama) |
| `stream_idle_timeout_secs` | `0` | Batas detik jeda maksimum antar byte upstream setelah byte pertama (6c); terlampaui → akhir yang sama. `0` = mati |
| `proxy` (opsional) | — | `{ url, username?, password? }` — `http://`/`https://`/`socks5://`, basic auth opsional. Client dibangun ulang saat reload yang valid; reload dengan proxy tidak valid ditolak utuh (lihat batasan di bawah) |

### `[[pool.keys]]`

| Kunci | Default | Arti |
|---|---|---|
| `name` | wajib | Label untuk log/metrik masa depan; dipakai sebagai kunci `snapshot_stats` |
| `key` | wajib non-kosong | Upstream API key; direkomendasikan `env:UPSTREAM_KEY_N`, plaintext lokal tetap didukung (ADR-0006) |
| `weight` | `1` | Probabilitas relatif weighted-random. `0` pada satu-satunya key = tidak terpilih (total bobot 0 → diperlakukan seperti pool kosong) |

Minimal satu key (validasi menolak pool kosong).

### `[models]`

| Kunci | Arti |
|---|---|
| `aliases` | Map `alias-klien → model-upstream` (bentuk lama: satu deployment implisit ke `[upstream]` global + pool global). Alias kosong/whitespace ditolak validasi. Nama upstream boleh sama untuk banyak alias (ingat efeknya ke injeksi, [05](05-prompt-injection.md)) |
| `strategies` | Map `alias → "weighted" &#124; "round_robin" &#124; "priority" &#124; "least_busy" &#124; "lowest_latency"`. Default `weighted`. Nama tak dikenal ditolak. Sejak 6b, `least_busy` mengurutkan berdasarkan attempt in-flight saat ini (terendah dulu) dan `lowest_latency` berdasarkan EMA latensi attempt selesai (terendah dulu; deployment tanpa sampel diurutkan sebagai 0 — eksplorasi awal). Metrik per deployment_id (deployment yang berbagi pool global berbagi metrik) dan terekspos di `/metrics` sebagai `gatewhy_deployment_in_flight` / `gatewhy_deployment_latency_us` |
| `deployments` | Map `alias → daftar deployment` (ADR-0007): tiap entri `{name, base_url, upstream_model, weight = 1, provider?, keys?}`. Deployment tanpa `keys` memakai pool global; dengan `keys`, pool-nya sendiri. Alias tanpa entri deployments memakai bentuk implisit lama. `provider` memilih adapter wire (ADR-0009): absen/tak dikenal = OpenAI passthrough, `"anthropic"`, `"azure"` (5c) |
| `profiles` | Map nama → profil model (7a, ADR-0010): `{provider?, upstream_model, context_window_tokens?, max_output_tokens?}`. `provider` menamai `[providers.*]`; absen = `[upstream]` global. Satu profil dapat dipakai banyak alias |
| `alias_profiles` | Map `alias → {model_profile, context_window_tokens?, inject?, system_prompt?, allowed_client_names?, parameters?, allow_streaming?, allow_tools?, auto_compact?, keep_recent_turns?, semantic_cache?, semantic_similarity?, semantic_ttl_secs?, embedding_model?}` (7a + 7b + 7c): alias mewarisi profil modelnya; satu deployment sintetis dibuat dari profil bila alias ini tidak punya entri `deployments`/`aliases`. Knob 7b semuanya opsional (absen = perilaku lama): `inject` menang atas tabel `[prompt.inject]`; `system_prompt` (dukungan `env:`) menggantikan prompt global bila injeksi aktif; `allowed_client_names` membatasi identitas yang boleh memakai alias (403 `model_not_allowed`; daftar kosong ditolak load); `parameters.defaults/maximums` mengisi/menolak `temperature`/`top_p`/`max_output_tokens` klien (400 `parameter_out_of_range`); `allow_streaming`/`allow_tools` false menolak dengan 400; `auto_compact` + `keep_recent_turns` (default 4) memadatkan turn tengah deterministik sebelum 413 — pasangan tool-call/tool-result tidak pernah dipisahkan. Knob 7c: `semantic_cache = true` + `embedding_model` mengaktifkan cache semantik per-(client, alias) via deployment OpenAI-compatible (`{base_url}/v1/embeddings`, key dari pool-nya); `semantic_similarity` default 0.95 (rentang `(0, 1]`), `semantic_ttl_secs` default 3600. Hanya chat non-streaming teks; streaming/tools/multimodal dilewati; kegagalan embedding selalu jatuh ke jalur normal |

Contoh multi-deployment:

```toml
[models.deployments]
"fast" = [
  { name = "primary", base_url = "https://a.example", upstream_model = "m1", weight = 2,
    keys = [ { name = "k1", key = "env:K1" } ] },
  { name = "backup",  base_url = "https://b.example", upstream_model = "m2" },
]
```

Field opsional per deployment: `circuit = { failure_threshold = 5, open_secs = 30 }`
(circuit breaker, ADR-0007) dan `request_timeout_secs` (timeout per-request
khusus deployment itu). Keduanya wajib `≥ 1` bila disetel.

Field khusus Azure (5c, hanya dipakai adapter `azure`): `deployment_name`
(nama deployment di path URL; default dari `upstream_model`) dan
`api_version` (query `api-version`; default `"2024-10-21"`). Keduanya
divalidasi URL-aman (tanpa `/ ? #` dan whitespace) saat config dimuat;
`base_url`-nya adalah root resource Azure
(mis. `https://res.openai.azure.com`).

### `[providers]`

| Kunci | Arti |
|---|---|
| `<nama>` | Profil provider bersama (7a, ADR-0010): `{base_url, provider?, api_version?, deployment_name?, region?, session_token?, keys?}`. Satu `base_url` + banyak API key didefinisikan sekali; deployment yang menunjuk profil ini **berbagi partition pool-nya** (`provider:<nama>` — cooldown/retire/semaphore key dibagi antar-alias). Field yang disetel langsung pada deployment selalu menang atas profil |

Contoh (7a):

```toml
[providers.main]
base_url = "https://api.example.com"
keys = [
  { name = "k1", key = "env:K1" },
  { name = "k2", key = "env:K2", weight = 2 },
]

[models.profiles.gpt-x]
provider = "main"
upstream_model = "gpt-x-big"
context_window_tokens = 200000

[models.alias_profiles.fast]
model_profile = "gpt-x"
context_window_tokens = 128000   # override khusus alias ini

[models.deployments]
"direct" = [
  { name = "d1", model_profile = "gpt-x", base_url = "https://direct.example.com" },
]
```

Pemilihan key di dalam satu deployment (7a): hanya key yang sehat (tidak cooldown/retired, slot concurrency tersedia bila dikonfigurasi); di antaranya yang **attempt in-flight-nya paling sedikit** dipilih lebih dulu, seri dipecah berdasarkan bobot key. Sisa kuota dari header upstream tidak dibaca (dinyatakan).

Field khusus Bedrock (5e, hanya dipakai adapter `bedrock`): `region`
(wajib bila `provider = "bedrock"` — masuk signing scope SigV4) dan
`session_token` (opsional, kredensial sementara AWS). `base_url`
adalah endpoint runtime lengkap
(mis. `https://bedrock-runtime.us-east-1.amazonaws.com`); gateway
tidak merekonstruksi host dari region. Pool key-nya berbentuk
`accessKeyId:secretAccessKey`.

Knob policy per-model/per-apikey (ADR-0008), semuanya opsional — absen =
perilaku lama persis:

| Knob | Di mana | Arti |
|---|---|---|
| `max_attempts` | deployment | Total attempt dalam deployment itu per request klien (“steps”); default mengikuti `1 + max_retries` global |
| `max_concurrency` | deployment | Semaphore in-flight per deployment; penuh → tidak eligible (fallback normal) |
| `max_concurrency` | entri key (`[[pool.keys]]` / keys deployment) | Semaphore in-flight per apikey; penuh → key dilewati |
| `max_context_tokens` | deployment | Estimasi token request `ceil(chars JSON/4)` dari body upstream final; melewati batas → `413 context_too_large` sebelum upstream. **Estimasi kasar**, bukan tokenisasi presisi |

### `[prompt]`

| Kunci | Default | Arti |
|---|---|---|
| `system_prompt` | `""` | Prompt operator. Kosong = injeksi mati untuk semua alias |
| `inject` | `{}` | Map `alias → bool`. Hanya alias ter-flag `true` yang menerima injeksi |

### `[cache]`

| Kunci | Default | Arti |
|---|---|---|
| `enabled` | `false` | Nyalakan cache exact-match in-memory. Mati = perilaku lama persis |
| `ttl_secs` | `300` | Umur entri cache (detik). Wajib `≥ 1` bila enabled |
| `max_entries` | `1024` | Batas jumlah entri; eviksi urutan-insert tertua. Wajib `≥ 1` bila enabled |

Hanya respons non-streaming 2xx yang disimpan; kunci = hash(path + deployment + body upstream final). Hit berheader `x-cache: HIT` (miss: `MISS` bila cache aktif) dan tetap tercatat di usage store. Jangan aktifkan untuk trafik yang memang harus selalu segar.

### `[telemetry]`

| Kunci | Default | Arti |
|---|---|---|
| `webhook_url` | — | URL POST generik untuk setiap record usage selesai (JSON: nama + angka saja, tanpa body/secret). Absen = exporter mati |
| `timeout_secs` | `5` | Timeout per pengiriman. Wajib `≥ 1` bila URL disetel |
| `queue_capacity` | `256` | Kapasitas antrean latar; penuh → event dibuang (terhitung), jalur request tidak pernah menunggu |

### `[health]`

| Kunci | Default | Arti |
|---|---|---|
| `probe_interval_secs` | `30` | Interval ticker `pool.probe()` (prod memakai 10) |

## Contoh (disederhanakan)

```toml
[server]
host = "127.0.0.1"
port = 8080
body_limit_mb = 16

[auth]
gateway_key = "env:GATEWAY_KEY"   # resolusi saat load; variabel hilang menolak load/reload

[upstream]
base_url = "https://inference.dahl.global"
connect_timeout_secs = 15
request_timeout_secs = 180
max_retries = 2
# proxy = { url = "socks5://user:pass@host:1080" }

[[pool.keys]]
name = "primary"
key = "sk-..."
weight = 1

[models.aliases]
"DeepSeek-Uncen" = "deepseek-ai/DeepSeek-V4-Flash-0731"

[prompt]
system_prompt = "..."
[prompt.inject]
"DeepSeek-Uncen" = true

[health]
probe_interval_secs = 10
```

## Validasi

Ditunda = ditolak (startup gagal `exit 1` / reload diabaikan + log error):

- file tidak ada / tidak terbaca / TOML malformed — pesan menamai field bermasalah;
- `server.body_limit_mb == 0`;
- `upstream.max_cooldown_secs == 0`, `upstream.retry_backoff_base_ms == 0`,
  `upstream.stream_heartbeat_secs == 0`, atau
  `upstream.retry_backoff_max_ms < retry_backoff_base_ms`;
- `pool.keys` kosong;
- `auth.gateway_key` kosong/whitespace;
- nama pool key kosong atau duplikat; secret pool key kosong/whitespace;
- ada alias kosong di `models.aliases`;
- referensi `env:VAR` menunjuk variabel yang tidak ada atau kosong. Error
  menyebut nama variabelnya saja. Saat startup load gagal; saat reload,
  config lama tetap aktif.

Yang **tidak** divalidasi hari ini (tanggung jawab operator): bobot `0` di
semua key dan `base_url` tidak reachable. Proxy URL yang tidak valid menjadi
error terstruktur dari `build_client` (bukan panic): saat startup proses
berakhir `exit 1`; saat reload, seluruh reload ditolak dan config + client
lama tetap aktif.

## Hot reload — apa yang berubah, apa yang tidak

Watcher (`notify`, `Modify`/`Create`) memuat ulang file; bila valid →
`AppConfig::swap` membangun client HTTP baru dari config baru **sebelum**
apa pun ditukar, lalu rebuild pool + ganti config + ganti client; bila
validasi **atau** build client gagal → config lama + client lama terus
melayani, error di-log. Detail semantik cooldown/retire saat
reload ada di [07-routing-resilience.md](07-routing-resilience.md).

| Berubah saat reload ✅ | Tidak berubah ❌ |
|---|---|
| Pool keys + bobot (+ reset state cooldown/retire/backoff) | `health.probe_interval_secs` (interval ticker dipasang sekali saat spawn) |
| Alias map, prompt + flag inject, gateway key | Bind `host`/`port` (perlu restart proses) |
| `max_retries` dan `body_limit_mb` (dibaca per request dari config aktif) | |
| **`[upstream]` proxy + timeout** (client dibangun ulang; attempt yang sedang berjalan tetap memakai snapshot client lamanya sampai selesai) | |

Reload yang ditolak (termasuk proxy tidak valid) tidak pernah menyisakan
keadaan setengah-tertukar: config, pool, dan client lama selalu utuh
bersama.

## Secret: aturan main file config

Keputusan pengikat ada di [ADR-0006](adr/0006-secret-management.md).

- Pola produksi yang direkomendasikan: config hanya berisi referensi
  `env:NAMA_VAR`, sedangkan nilai aslinya di-inject supervisor/container
  ke environment proses. Binary tidak memuat file `.env` otomatis.
- Referensi dapat dipakai pada gateway key, pool key, password proxy, dan
  system prompt. Plaintext lokal tetap didukung untuk kompatibilitas dan
  pengembangan, tetapi file yang pernah memuat plaintext tidak boleh
  dianggap bersih bila pernah ter-commit atau dibagikan.
- Environment proses tidak berubah saat file config di-reload. Rotasi
  variabel env membutuhkan restart proses atau supervisor yang me-restart
  proses; perubahan referensi di TOML dapat di-hot-reload bila variabel
  barunya sudah tersedia.
- Semua secret di memori bertipe `SecretString`: `Debug` hanya mencetak
  `[REDACTED]`, buffer di-zeroize saat drop, dan plaintext hanya dibuka
  lewat `expose()` di titik pemakaian yang disengaja.
- `config.toml` plaintext tetap masuk `.gitignore`; `.env` dan varian
  lokalnya juga diabaikan, kecuali `.env.example`.
- `config.example.toml` dan `.env.example` hanya berisi placeholder serta
  nama variabel. Tidak ada contoh yang boleh menyerupai secret asli.
