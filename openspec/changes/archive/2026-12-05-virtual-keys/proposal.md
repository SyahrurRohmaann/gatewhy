# Proposal — Virtual Key Per-Klien (Tahap 4.1)

## Why

Hari ini seluruh klien berbagi satu gateway key: tidak ada identitas
per-klien, tidak ada allowlist model, tidak ada expiry — dan tidak ada
yang dapat di-rate-limit atau di-budget per klien di langkah Tahap 4
berikutnya. Change ini memperkenalkan identitas klien sebagai fondasi,
tanpa mematahkan gateway key lama.

## What Changes

- Skema config baru `[[auth.client_keys]]`:
  `{ name, key_hash?, key_env?, allowed_models?, expires_at? }`.
  Operator menyimpan hash SHA-256 atau referensi `env:`; plaintext
  tidak pernah perlu tertulis di file yang ter-commit.
- Auth baru `authenticate(token) -> Option<ClientIdentity>`:
  master key ([auth].gateway_key) → identitas `master` (semua model);
  client key yang cocok & belum kedaluwarsa → identitasnya;
  selain itu tidak teridentifikasi (401 seperti sebelumnya).
- Allowlist: identitas dengan `allowed_models` hanya boleh memakai
  alias di daftarnya (403 `model_not_allowed` param `model` di luar
  itu), dan `GET /v1/models` hanya menampilkan alias yang diizinkan.
- Record usage membawa `client_name`; pemilih deployment tidak berubah.
- Helper pembuatan hash untuk operator didokumentasikan
  (`gateway key-hash` tidak dibuat; cukup SHA-256 hex dari token —
  didokumentasikan di docs/06 dengan contoh perintah).

## Out of Scope

- Store dinamis/DB dan Admin API (poin 5) — sumber data change ini
  adalah config file seperti sebelumnya; modul `auth.rs` menjadi
  seam-nya.
- Rotasi otomatis / tampilan-sekali saat pembuatan (itu urusan Admin API).

## Roadmap & ADR

- Tahap roadmap: Tahap 4 poin 1.
- ADR terdampak: memperluas ADR-0006 (hashing tetap SHA-256; simpan hash).

## Capabilities

### Modified Capabilities

- `config`: skema client_keys + validasi.
- `proxy-routing`: identitas klien, allowlist, models list per identitas.

## Impact

- Kode: modul baru `gateway/src/auth.rs`, `config.rs`, `proxy.rs`, `lib.rs` (pub mod), test unit+e2e.
- API: perilaku untuk pemegang gateway key lama identik; client keys baru adalah tambahan aditif. Error baru: 403 `model_not_allowed`.
- Dependensi: tidak ada baru.

## Verification

- [ ] `cargo test` hijau
- [ ] `cargo clippy -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
