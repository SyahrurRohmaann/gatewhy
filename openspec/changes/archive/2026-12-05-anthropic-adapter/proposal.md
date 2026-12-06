# Proposal — Adapter Anthropic (5a: Non-Streaming)

## Why

ADR-0009 membuka translasi wire-format per-deployment. Anthropic adalah
adapter pertama (urutan roadmap Tahap 5): deployment `provider = "anthropic"`
tidak berbicara dialek OpenAI — ia berbicara Messages API. Tanpa
adapter, deployment Anthropic tidak dapat dipakai sama sekali.

## What Changes

- Trait `Provider` (`gateway/src/provider/mod.rs`) dengan adapter
  Anthropic: membangun URL `/v1/messages`, headers `x-api-key` +
  `anthropic-version`, menerjemahkan body OpenAI chat → Messages,
  dan respons Messages → bentuk OpenAI chat completion.
- Golden tests untuk pasangan request/response non-streaming.
- Endpoint OpenAI kita (`chat/completions`) yang menunjuk deployment
  anthropic diterjemahkan dua arah.
- `stream: true` ke deployment anthropic **ditolak eksplisit 400**
  di change ini (streaming menyusul di 5b) — bukan diteruskan mentah.
- Endpoint native gateway `POST /v1/messages`: diteruskan ke
  deployment anthropic yang aliasnya cocok bila model dikirim;
  tanpa model, deployment anthropic pertama dalam order strategi.
  (Permukaan native dicakup di change ini secara minimal: passthrough
  dengan auth anthropic, tanpa translasi.)

## Out of Scope

- Streaming Anthropic (5b), adapter lain (5c–e).

## Roadmap & ADR

- Tahap roadmap: Tahap 5 langkah a.
- ADR: ADR-0009.

## Capabilities

### Modified Capabilities

- `proxy-routing`: deployment anthropic dilayani lewat adapter; permukaannya tetap endpoint OpenAI kita + native messages.

## Impact

- Kode: modul baru `provider/mod.rs` + `provider/anthropic.rs`, `proxy.rs` (forward/relay memakai adapter), `lib.rs` (route messages native).
- Test: golden files + e2e dengan fake Anthropic upstream.

## Verification

- [ ] `cargo test` hijau (termasuk golden)
- [ ] `cargo clippy -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
