# Proposal — POST /v1/completions (Legacy)

## Why

Tahap 2 item kedua: endpoint legacy text-completions masih dipakai
banyak klien lama. Gateway yang sudah meneruskan chat kini harus
meneruskannya dengan mesin yang sama (auth/pool/alias/relay SSE),
**tanpa** prompt injection — legacy completions adalah prompt mentah,
bukan `messages`.

## What Changes

- Route baru `POST /v1/completions` (+ GET seperti pola yang ada).
- Auth, body limit, alias resolution, loop attempt, envelope error,
  request ID, dan usage recording yang sama dengan chat.
- Validasi khas: field `prompt` wajib ada (string atau array string);
  absen → 400 `missing_prompt` param `"prompt"`.
- `stream: true` didukung sama seperti chat (SSE relay + heartbeat,
  `include_usage` diinjeksikan bila klien tidak menyetelnya).
- **Tanpa** prompt injection.

## Out of Scope

- Mengubah jalur chat dengan cara apa pun.

## Roadmap & ADR

- Tahap roadmap: Tahap 2 (item 2 dari 4).
- ADR terdampak: tidak ada.

## Capabilities

### Modified Capabilities

- `proxy-routing`: endpoint completions legacy sebagai passthrough streaming-capable.

## Impact

- Kode: `gateway/src/lib.rs`, `gateway/src/proxy.rs`, `gateway/tests/e2e.rs`.
- API: route baru aditif; permukaan lain tidak berubah.
- Dependensi: tidak ada.
- Test: e2e sukses non-streaming (rewrite model), sukses streaming
  (chunk + [DONE] + rewrite), validasi prompt hilang, auth 401.

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
