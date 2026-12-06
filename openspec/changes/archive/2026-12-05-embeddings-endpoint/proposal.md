# Proposal — POST /v1/embeddings

## Why

Tahap 2 membuka permukaan dialek OpenAI yang sama tanpa provider adapter
baru. Embeddings adalah endpoint pertama: klien yang memakai gateway
untuk chat kini juga ingin satu endpoint untuk vektor embedding, dengan
auth, pool, dan alias yang sama — dan **tanpa** prompt injection (tidak
ada `messages` untuk diinjeksi).

## What Changes

- Route baru `POST /v1/embeddings` (dan GET seperti pola chat).
- Auth gateway yang sama; body limit yang sama; alias model diresolve
  seperti chat; field selain `model` diteruskan verbatim.
- Validasi khas endpoint: `input` wajib ada (string atau array string);
  tidak adanya → 400 `missing_input` dengan `param="input"`.
- **Tanpa** prompt injection dan tanpa injeksi `include_usage`
  (embeddings tidak streaming).
- Loop attempt/pool/relay JSON yang sama dengan chat (termasuk
  Retry-After, backoff, envelope error, request ID, usage record).

## Out of Scope

- Endpoint Tahap 2 lainnya (completions/responses/moderations) —
  change terpisah dengan pola yang sama.
- Provider adapter baru (ADR-0002 tetap).

## Roadmap & ADR

- Tahap roadmap: Tahap 2 (item 1 dari 4).
- ADR terdampak: tidak ada.

## Capabilities

### Modified Capabilities

- `proxy-routing`: endpoint embeddings dengan auth/alias/pool/relay yang sama, tanpa injeksi.

## Impact

- Kode: `gateway/src/lib.rs` (route), `gateway/src/proxy.rs` (handler passthrough bersama + validasi input), `gateway/tests/e2e.rs`.
- API: route baru; permukaan lain tidak berubah.
- Dependensi: tidak ada.
- Test: e2e (sukses dengan alias rewrite + usage pass-through; 400 tanpa input; 401 tanpa auth; 429 rotation memakai pool yang sama).

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
