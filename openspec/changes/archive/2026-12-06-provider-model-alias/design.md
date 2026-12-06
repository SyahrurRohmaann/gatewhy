# Design — Provider / Model / Alias profiles

## Context

`deployments_for(alias)` adalah satu titik resolusi yang sudah
dipakai semua pemakai (proxy, metrics, pool rebuild membaca
config mentah untuk keys-nya). Perubahan dilakukan di titik itu
plus di cara `PoolState::rebuild` menanam key per partition.

## Decisions

### 1. Skema TOML aditif

```toml
[providers.main]
base_url = "https://api.example.com"
provider = "anthropic"          # opsional; default OpenAI passthrough
keys = [ { name = "k1", key = "env:K1" }, { name = "k2", key = "env:K2" } ]
# api_version / deployment_name / region / session_token opsional

[models.profiles.gpt-x]
provider = "main"
upstream_model = "gpt-x-big"
context_window_tokens = 200000
max_output_tokens = 8192

[models.alias_profiles.fast]
model_profile = "gpt-x"
context_window_tokens = 128000   # opsional; override alias milik 7b nanti

[models.deployments]
"fast" = [
  { name = "d1", model_profile = "gpt-x" },
]
"direct" = [
  { name = "d1", provider_profile = "main", upstream_model = "gpt-x-big" },
]
```

- `aliases` lama (`alias = upstream_model`) tetap bekerja dan
  **tidak** perlu diubah. Alias yang hanya ada di
  `alias_profiles` (tanpa entri `aliases`/`deployments`) ter-resolve
  menjadi satu deployment implisit dari profil modelnya —
  ini cara baru mengekspos model yang sama sebagai banyak alias:
  buat alias_profiles baru yang menunjuk profil yang sama.
- Prioritas resolusi alias untuk `deployments_for`:
  1. entri `[models.deployments]` (bentuk lama/baru),
  2. `alias_profiles` dengan `model_profile`,
  3. `aliases` lama (implisit global) — perilaku lama persis.

### 2. Pool partition efektif

`ResolvedDeployment.pool_id` (baru) menggantikan logika
`uses_global_pool ? "" : id` yang tersebar:

- deployment dengan `keys` lokal → `id`-nya sendiri (lama);
- deployment dengan `provider_profile` menunjuk profil bernama
  `main` → `provider:main` (baru; SEMUA deployment yang menunjuk
  profil yang sama berbagi partition ini — termasuk alias yang
  berbeda);
- selainnya → `""` (pool global lama).

`PoolState::rebuild` menanam key ProviderProfile ke partition
`provider:<name>` dengan validasi nama/secret yang sama seperti
pool lain. `uses_global_pool` dipertahankan sebagai turunan
(`pool_id == ""`) agar pemakai lama tidak berubah.

Breaker & metrik attempt (6b) per deployment tetap per `dep.id`
(routing level deployment), sedangkan cooldown/retire/semaphore
key per partition — jadi provider bersama berbagi kesehatan key
tetapi tidak mencampur statistik rutenya. Dinyatakan.

### 3. Pemilihan key: least-in-flight di antara yang sehat

`select_in` saat ini: kumpulkan eligible → weighted-random,
melewati key yang semafornya penuh. Perubahan 7a:

- Track in-flight per key (AtomicU64 di state key; naik di saat
  permit diperoleh… — permit sudah menjadi sinyal yang sama:
  `available_permits` pada semaphore key bila terkonfigurasi.
  Untuk key tanpa cap, tidak ada semaphore — karena itu counter
  in-flight per key ditambahkan, dinaikkan saat key dipilih,
  diturunkan saat `SelectedKey` drop (RAII yang sudah ada pada
  permit, diperluas ke counter).
- Pemilihan: dari eligible (available = tidak cooldown/retired
  dan permit tersedia bila ada), pilih yang in-flight-nya
  terendah; kelompok dengan nilai terendah itu dibagi dengan
  bobot key (weighted-random di dalam kelompok). Pada beban
  semua-nol, perilaku = weighted lama persis.

Sisa kuota header (`x-ratelimit-*`) **tidak** dibaca: dinyatakan.
Key dengan tier berbeda diatur lewat `weight` + manual priority
di luar cakupan 7a (weight sudah ada).

### 4. Validasi

- Nama profil kosong/duplikat → tolak.
- `models.profiles.<x>.provider` menunjuk profil tak terdefinisi
  → tolak. `model_profile` pada alias/deployment tak terdefinisi
  → tolak. `provider_profile` pada deployment tak terdefinisi → tolak.
- `context_window_tokens`/`max_output_tokens` = 0 bila disetel → tolak.
- Key di ProviderProfile: nama unik dalam profil, secret tak kosong,
  max_concurrency ≥ 1 bila disetel (pola yang sama).
- ProviderProfile dengan `provider = "bedrock"` tanpa `region`
  pada profil **maupun** deployment → tolak (pola 5e berlaku
  sesudah resolusi; validasi deployment lama untuk field langsung
  tetap ada).

### 5. Rantai override (bumbu profil yang dibawa ResolvedDeployment)

`ResolvedDeployment` memperoleh:
- `provider_profile: Option<String>`, `model_profile: Option<String>`
- `context_window_tokens: Option<u64>` = deployment ?? alias ??
  model ?? provider?? (provider tidak punya field ini di 7a) ?? None
- `max_output_tokens: Option<u64>` = deployment?? model ?? None —
  deployment saat ini tidak punya field ini; hanya model. (7b
  dapat menambahkannya di level alias.)
- `pool_id: String` efektif seperti keputusan 2.

Field fisik (`base_url`, `upstream_model`, `provider`,
azure/bedrock fields) di-resolve dengan prioritas:
deployment langsung > model_profile > provider_profile > global
`[upstream]`.
