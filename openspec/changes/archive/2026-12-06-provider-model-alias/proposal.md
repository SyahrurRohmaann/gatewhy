# Proposal — Provider / Model / Alias profiles (Tahap 7a)

## Why

Config saat ini memaksa penduplikasian: satu `base_url` + pool key
didefinisikan berulang per deployment, dan satu model upstream
yang diekspos sebagai banyak alias tidak punya tempat default
bersama. Operator butuh: (1) satu provider/`base_url` menampung
banyak API key dengan routing terbaik, (2) satu model → banyak
alias, (3) default per model yang dapat ditimpa per alias.

## What Changes

- Section config baru yang **aditif** (config lama identik):
  - `[providers.<name>]` — profil provider bersama: `base_url`,
    `provider`, `keys[]`, `api_version`, `deployment_name`,
    `region`, `session_token`.
  - `[models.profiles.<name>]` — profil model: `provider` (nama
    ProviderProfile), `upstream_model`, `context_window_tokens`,
    `max_output_tokens`.
  - `[models.alias_profiles.<alias>]` — override per alias:
    entri awal `model_profile` + `context_window_tokens` opsional
    (override operasional lebih lanjut di 7b).
- Deployment dapat diringkas dengan `provider_profile` dan/atau
  `model_profile`; field langsung pada deployment menang.
- Pool bersama per provider: deployment ber-`provider_profile`
  tanpa `keys` sendiri memakai partition pool `provider:<name>`
  (berbagi cooldown/breaker/metrik dengan semua deployment
  provider itu). Tanpa `keys` dan tanpa profil → pool global
  seperti sebelumnya.
- Pemilihan key: hanya key healthy (available + slot concurrency)
  eligible; di antaranya yang **beban in-flight-nya terendah**
  dipilih lebih dulu, tie-break dengan bobot key. Ini menggantikan
  weighted-random murni untuk pemilihan key; perilaku lama
  (weighted) tetap dapat diprediksi pada beban nol-seragam karena
  tie-break berbobot bekerja sama. Sisa kuota header upstream
  **tidak** dibaca (dinyatakan; upstream tidak konsisten).
- `ResolvedDeployment` memperoleh profil konteks
  (`provider_profile`, `model_profile`, `context_window_tokens`,
  `max_output_tokens`, `pool_id` efektif) — pemakai lama tidak
  berubah bentuk eksternalnya.

## Out of Scope

- Override operasional per alias lanjutan (guardrail akses,
  parameter sampling, timeout/cache per alias) — 7b.
- Auto-compact — 7b.
- Semantic cache / Realtime / share — 7c/7d/7e.

## Roadmap & ADR

- Tahap roadmap: Tahap 7 langkah a. Keputusan operator 2026-12-06.
- ADR: ADR-0010 (baru; melengkapi ADR-0007/0008).

## Capabilities

### Modified Capabilities

- `config`: section profil baru + validasi referensi.
- `key-pool`: pool bersama per provider + pemilihan key berbasis in-flight.

## Impact

- Kode: `config.rs` (skema profil + resolusi + validasi), `pool.rs` (partition provider bersama dari config; pemilihan key least-in-flight), `proxy.rs` (pool_id efektif dari resolusi), `metrics` (label tetap dep id).
- Test: unit resolusi profil (rantai override, kompatibilitas lama), unit pemilihan key (least-busy di antara key sehat), e2e: dua alias menunjuk provider yang sama berbagi pool — key tunggal yang cooldown di alias A juga cooldown untuk alias B; alias baru dari model yang sama ter-resolve.

## Verification

- [x] `cargo test` hijau
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
