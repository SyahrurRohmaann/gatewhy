# Proposal — Adapter Azure OpenAI (Tahap 5c)

## Why

Deployment Azure OpenAI memakai dialek yang sama dengan OpenAI di
permukaan chat, tetapi dua hal berbeda di wire: URL-nya berbentuk
`{resource}/openai/deployments/{deployment}/chat/completions?api-version=...`
dan auth-nya header `api-key` (bukan Bearer). Hari ini gateway hanya
bisa menjangkau Azure lewat permukaan OpenAI passthrough dengan
`base_url` yang sudah menyertakan path deployment — rapuh dan tidak
terekpresikan di config.

## What Changes

- Provider label baru `azure` pada deployment; field config opsional
  per deployment:
  - `api_version` (string) — dikirim sebagai query `api-version`;
    default `"2024-10-21"` bila absen (dinyatakan, dapat di-override
    operator per deployment).
  - `deployment_name` — nama deployment Azure; default dari
    `upstream_model` bila absen.
- Adapter `AzureProvider`:
  - URL: `{base_url}/openai/deployments/{deployment_name}/{path}?api-version={api_version}`
    untuk path `chat/completions`, `completions`, `embeddings`.
    Untuk `responses`/`moderations` path yang sama dipakai
    (endpoint Azure-nya mengikuti pola deployment yang sama).
  - Auth: header `api-key: <pool key>`; **tanpa** Bearer.
  - Body: **verbatim** (dialek OpenAI identik) — termasuk alias
    model yang sudah ditulis ulang upstream oleh build_body loop.
  - Response: identity translation (seperti OpenAI passthrough).
  - Streaming: didukung (`supports_streaming() = true`), relay SSE
    passthrough yang sudah ada; usage diekstrak seperti biasa.
- `provider/mod.rs`: route label `azure` ke adapter baru; label tak
  dikenal tetap passthrough (ADR-0002).

## Out of Scope

- Header `api-key` vs Entra/ID token (token provider menyusul bila
  kebutuhan nyata muncul).
- Endpoint Azure non-chat (images/audio/files) — artefak Tahap 2/6.

## Roadmap & ADR

- Tahap roadmap: Tahap 5 langkah c.
- ADR: ADR-0009 (tidak berubah — adapter baru mengikuti pola yang sama).

## Capabilities

### Modified Capabilities

- `proxy-routing`: deployment berlabel `azure` dilayani lewat adapter Azure.

## Impact

- Kode: `provider/azure.rs` (baru), `provider/mod.rs`, `config.rs` (field `api_version`/`deployment_name` pada skema deployment + validasi URL-aman), e2e + golden URL test.
- Test: golden URL untuk tiga path utama + e2e (header api-key, query api-version, body verbatim, streaming relay).

## Verification

- [x] `cargo test` hijau
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
