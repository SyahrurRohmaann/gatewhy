# Proposal — Satu alias, banyak model dari provider berbeda (multi-model alias)

## Why

Operator membutuhkan satu nama alias publik yang dapat
menunjuk **beberapa model upstream dari provider yang berbeda**
(mis. `fast` → GPT dari OpenAI **dan** Claude dari Anthropic),
dengan gateway memilih deployment per strategi alias yang sudah
ada dan menerjemahkan dialek per deployment.

Kemampuan resolusinya sebenarnya sudah ada sejak 7a: satu alias
dapat memiliki banyak deployment, dan tiap deployment dapat
menunjuk profil model/provider mana pun; proxy memilih adapter
per deployment (ADR-0009). Yang belum ada adalah **cara
mendeklarasikannya yang terbaca** dan jaminan kontraknya.

## What Changes

- **Shorthand daftar profil di alias**: `AliasProfile` memperoleh
  field baru `model_profiles: Option<Vec<String>>` (daftar nama
  ModelProfile, tak kosong bila disetel). Bila disetel (dan alias
  ini tidak punya entri `[models.deployments]` eksplisit),
  `deployments_for` menghasilkan satu deployment sintetis per
  profil dalam urutan daftar — tiap deployment mewarisi profil
  model+providernya sendiri, dengan override alias (7b/7c knob)
  tetap berlaku seragam untuk semua deployment alias itu.
- **Prioritas resolusi** (tidak berubah untuk bentuk lama):
  1. `[models.deployments]` eksplisit per alias,
  2. `alias_profiles` dengan `model_profiles` (>1 menghasilkan
     banyak deployment; tepat 1 identik dengan `model_profile`),
  3. `alias_profiles` dengan `model_profile` tunggal (lama),
  4. `aliases` lama (implisit global).
- `model_profile` tunggal dan `model_profiles` **tidak boleh**
  sama-sama disetel pada alias yang sama (validasi menolak —
  deklarasi ambigu).
- Nama deployment sintetis dari daftar profil memakai nama
  profilnya (stabil dan terbaca di metrics/log).
- **Kontrak dialek campuran**: alias multi-model dilayani lewat
  mesin attempt yang sudah ada — tiap deployment diterjemahkan
  adapter-nya sendiri (OpenAI passthrough / Anthropic / Azure /
  Gemini / Bedrock), respons selalu diback-translate ke bentuk
  OpenAI terlihat klien, dan `model` pada respons/stream selalu
  alias publik. Fallback antar-deployment (termasuk beda dialek)
  mengikuti outcome handling yang sudah ada.
- Halaman konsol `/model` menampilkan komposisi alias
  multi-model (daftar upstream model per alias) dari data yang
  sudah tersedia (`/v1/models` tidak berubah; komposisi dibaca
  dari `/metrics` per upstream_model — tanpa endpoint baru).

## Out of Scope

- `model_profiles` pada entri deployment tunggal (deployment
  tetap menunjuk tepat satu profil model — fan-out terjadi di
  level alias, dinyatakan).
- Router berbasis isi prompt (klasifikasi request ke model
  tertentu) — pemilihan tetap strategi alias yang sudah ada.
- Endpoint embeddings/responses lintas dialek dinyatakan tetap
  apa adanya (adapter yang ada; janji baru tidak dibuat).

## Roadmap & ADR

- Keputusan operator 2026-12-07.
- ADR: ADR-0010 tidak berubah (ini pengisian bentuk deklarasinya).

## Capabilities

### Modified Capabilities

- `config`: field `model_profiles` + validasi.
- `proxy-routing`: jaminan kontrak alias multi-model/multi-dialek.

## Impact

- Kode: `config.rs` (field + validasi + resolusi fan-out),
  `gateway/web/model.html` (komposisi alias).
- Test: unit resolusi (fan-out, prioritas, konflik field, profil
  tak dikenal di dalam daftar); e2e: alias berisi deployment
  OpenAI + Anthropic — request dilayani salah satunya, fallback
  ke dialek lain saat yang pertama gagal, respons selalu bentuk
  OpenAI dengan model = alias.

## Verification

- [x] `cargo test` hijau
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
