# ADR-0010 — Provider / model / alias profiles

- Status: Accepted
- Merevisi: ADR-0007 (melengkapi, tidak mengganti), ADR-0008 (konteks)
- Keputusan operator 2026-12-06: satu provider/`base_url` menampung
  banyak API key; satu model upstream dapat menjadi banyak alias;
  pengaturan default per model dapat ditimpa lebih detail per alias.
  Semantic cache hanya per-client; Realtime fase pertama hanya
  OpenAI-compatible `{base_url}/v1`; halaman share tetap berlaku
  setelah restart (dikerjakan pada change terkait masing-masing).

## Keputusan

1. **Tiga profil aditif di atas config lama.**
   - `[providers.<name>]`: profil provider bersama — `base_url`,
     `provider` (dialek ADR-0009), key pool (`keys[]`), dan field
     khusus provider yang sudah ada (`api_version`,
     `deployment_name`, `region`, `session_token`).
   - `[models.profiles.<name>]`: profil model — `provider` (nama
     ProviderProfile), `upstream_model`, `context_window_tokens`,
     `max_output_tokens` opsional. ModelProfile adalah tempat
     default per model.
   - `[models.alias_profiles.<alias>]`: override per alias yang
     mewarisi ModelProfile-nya. Alias lama `[models.aliases]`
     `alias = upstream_model` dan `[models.deployments]` tetap
     valid dengan arti identik.
2. **Resolusi → `ResolvedDeployment` yang sama.** Setiap alias
   menghasilkan daftar deployment ter-resolve melalui rantai
   `Global < ProviderProfile < ModelProfile < Alias < Deployment`.
   Bentuk lama dipertahankan apa adanya: deployment implisit
   memakai pool global (`""`), deployment eksplisit tanpa `keys`
   memakai pool global, dengan `keys` memakai pool sendiri.
   Deployment yang menunjuk ProviderProfile memakai pool
   **provider bersama** (`provider:<name>` sebagai partition id)
   sehingga banyak deployment/alias pada provider yang sama
   berbagi cooldown, concurrency permit, breaker, dan metrik key
   yang sama — satu pool key untuk satu akun/provider, bukan
   digandakan per alias.
3. **Deployment boleh diringkas.** Entri deployment baru boleh
   menunjuk `model_profile` dan/atau `provider_profile`; field
   fisik (`base_url`, `upstream_model`, `provider`, `keys`)
   yang disetel langsung tetap menang atas profil (override
   deployment adalah yang paling spesifik). Deployment dengan
   `provider_profile` tetapi tanpa `keys` memakai pool provider;
   dengan `keys` memakai pool sendiri (perilaku lama).
4. **Routing banyak key sehat dulu, sibuk kemudian.**
   Urutan pemilihan key dalam satu deployment tidak berubah
   untuk strategi lama: hanya key yang available (tidak cooldown/
   retired) dan slot concurrency-nya tersedia yang eligible.
   Di antara eligible, pemilihan memakai **beban in-flight
   terendah dulu**, lalu bobot sebagai tie-break berbobot —
   bukan sisa kuota header (upstream tidak konsisten mengirimnya;
   dinyatakan). Key yang sama pada provider dengan limit gabungan
   akun tetap berbagi cooldown 429 dari upstream (alasan nyata
   limit gabungan ditangani lewat cooldown, bukan asumsi rotasi).
5. **Semua knob baru opsional, default = perilaku lama.**
   Config yang ada lolos apa adanya; tidak ada field wajib baru.
   Validasi menolak referensi profil tak dikenal, duplikat nama
   profil/key, dan angka nol pada knob yang bila disetel harus ≥ 1.

## Konsekuensi

- Satu `base_url` + banyak key didefinisikan sekali di
  ProviderProfile; menambah alias/model tidak menggandakan pool.
- Satu model upstream dapat diekspos sebagai banyak alias dengan
  default bersama dari ModelProfile dan override per alias
  (7b menambahkan override operasionalnya).
- `deployments_for()` adalah satu-satunya titik resolusi;
  proxy/pool/metrics tidak berubah kontrak memakainya.
