# Tasks — Provider / Model / Alias profiles (7a)

## 1. Skema + resolusi (config.rs)

- [x] 1.1 Struct `ProviderProfile` (`[providers.<name>]`) + `ModelProfile` (`[models.profiles.<name>]`) + `AliasProfile` (`[models.alias_profiles.<alias>]`); field `provider_profile`/`model_profile` opsional pada `Deployment` (`base_url`/`upstream_model` kini opsional bila profil menyediakannya)
- [x] 1.2 `ResolvedDeployment`: tambah `provider_profile`, `model_profile`, `context_window_tokens`, `max_output_tokens`, `pool_id`; resolusi rantai Global < Provider < Model < Alias < Deployment di `deployments_for` (prioritas: deployments > alias_profiles > aliases lama); deployment dengan `provider_profile` tanpa keys → pool_id `provider:<name>`
- [x] 1.3 Validasi: nama profil kosong/duplikat, referensi tak dikenal, nol pada knob konteks, bedrock region wajib sesudah resolusi profil; env-ref resolution untuk key ProviderProfile. Deployment eksplisit tanpa profil dan tanpa base_url tetap ditolak (tidak jatuh diam-diam ke global)
- [x] 1.4 `resolve_model` bekerja untuk profil baru; `should_inject` tidak berubah (ruang lingkup injeksi tetap alias lama — injeksi per-alias adalah 7b)

## 2. Pool bersama + pemilihan key (pool.rs, proxy.rs)

- [x] 2.1 `PoolState::rebuild`: tanam key ProviderProfile ke partition `provider:<name>` (+ semaphore per key)
- [x] 2.2 `select_in`: counter in-flight per key (RAII di SelectedKey); pemilihan = eligible sehat → in-flight terendah → weighted di dalam kelompok; perilaku beban-nol identik weighted lama. Signature menjadi `Arc<Self>` agar counter seimbang di Drop
- [x] 2.3 `proxy.rs`/`metrics.rs`: pakai `dep.pool_id` efektif menggantikan cabang `uses_global_pool` tersebar; `is_ready` mengenali alias_profiles

## 3. Test

- [x] 3.1 Unit resolusi: profil lengkap, override field per level, alias_profiles-only alias, kompatibilitas (`aliases` lama, deployments lama)
- [x] 3.2 Unit validasi: referensi tak dikenal, nol konteks (profil ter-cover; duplikat nama profil tidak mungkin via TOML map — duplikat key di dalam profil ter-cover)
- [x] 3.3 Unit pemilihan key: key sibuk dilewati saat ada yang idle (in-flight), semua idle → distribusi berbobot tetap masuk akal
- [x] 3.4 E2E: dua alias → provider yang sama: key kena 429 di alias A → alias B tidak memakai key itu (cooldown bersama, partition `provider:main`)

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (94 unit + 74 e2e + golden + live skip; satu kegagalan e2e timing sekali jalan, tidak berulang)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (06-config profil, 11-roadmap, ADR-0010 + index, config.example menyusul di 7b)

## Workflow follow-up

- Archive setelah hijau; 7b (override alias + auto-compact) menyusul.
