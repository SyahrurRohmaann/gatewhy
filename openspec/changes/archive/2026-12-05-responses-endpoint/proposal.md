# Proposal — POST /v1/responses

## Why

Tahap 2 item ketiga: Responses API adalah permukaan utama SDK OpenAI
terbaru. Gateway meneruskannya dengan mesin yang sama (auth/pool/alias/
relay termasuk SSE), **tanpa** prompt injection — `instructions` klien
adalah milik klien dan tidak boleh disentuh gateway.

## What Changes

- Route baru `POST /v1/responses` (+ GET seperti pola yang ada).
- Auth, body limit, resolve alias, loop attempt, envelope error,
  request ID, usage recording sama seperti chat/completions.
- Validasi khas: field `input` wajib ada (string, array, atau object
  pesan/item); absen → 400 `missing_input` param `"input"`.
- `stream: true` didukung (SSE relay + heartbeat + event error
  mid-stream yang sama); `include_usage` diinjeksikan bila klien
  tidak menyetelnya (semantik Responses: usage ada di event terminal).
- **Tanpa** prompt injection: field `instructions` diteruskan verbatim.

## Out of Scope

- Translasi Responses ↔ Chat Completions (upstream Native Responses
  diasumsikan; ADR-0002 tetap).

## Roadmap & ADR

- Tahap roadmap: Tahap 2 (item 3 dari 4).
- ADR terdampak: tidak ada.

## Capabilities

### Modified Capabilities

- `proxy-routing`: endpoint Responses sebagai passthrough streaming-capable.

## Impact

- Kode: `gateway/src/lib.rs`, `gateway/src/proxy.rs`, `gateway/tests/e2e.rs`.
- API: route baru aditif.
- Dependensi: tidak ada.
- Test: e2e non-streaming (rewrite model), streaming (event + [DONE]),
  validasi input hilang, auth 401, instructions tidak disentuh.

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
