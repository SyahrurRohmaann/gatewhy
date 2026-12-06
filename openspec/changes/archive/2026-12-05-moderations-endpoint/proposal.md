# Proposal — POST /v1/moderations

## Why

Tahap 2 item terakhir: moderations adalah endpoint tanpa generasi —
klien mengirim teks untuk dinilai. Gateway meneruskannya dengan mesin
yang sama (auth/pool/relay), tanpa injeksi dan tanpa streaming. Ini
menutup permukaan dialek yang tercantum di roadmap Tahap 2.

## What Changes

- Route baru `POST /v1/moderations` (+ GET seperti pola yang ada).
- Auth, body limit, loop attempt, envelope error, request ID sama.
- Validasi khas: field `input` wajib ada (string atau array string);
  absen → 400 `missing_input` param `"input"`.
- **`model` opsional**: bila klien menyetelnya, diresolve lewat alias
  seperti endpoint lain; bila absen, body diteruskan tanpa field
  `model` (upstream memakai default-nya).
- Tanpa prompt injection, tanpa streaming, tanpa `include_usage`.

## Out of Scope

- Menjalankan moderasi lokal/guardrail — itu Tahap 4 poin 7, bukan
  passthrough endpoint ini.

## Roadmap & ADR

- Tahap roadmap: Tahap 2 (item 4 dari 4 — penutup).
- ADR terdampak: tidak ada.

## Capabilities

### Modified Capabilities

- `proxy-routing`: endpoint moderations sebagai passthrough JSON.

## Impact

- Kode: `gateway/src/lib.rs`, `gateway/src/proxy.rs`, `gateway/tests/e2e.rs`.
- API: route baru aditif.
- Dependensi: tidak ada.
- Test: e2e sukses (dengan dan tanpa model), validasi input hilang, auth 401.

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
