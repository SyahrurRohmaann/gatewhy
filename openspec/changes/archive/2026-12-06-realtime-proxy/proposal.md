# Proposal — Realtime WebSocket proxy (Tahap 7d)

## Why

API Realtime (voice/multimodal OpenAI-compatible) memakai
WebSocket persisten dua arah, bukan HTTP request/response.
Gateway saat ini tidak dapat meneruskannya sama sekali.
Operator membutuhkan Realtime sebagai bagian dari permukaan
OpenAI-compatible yang sama: auth gateway, alias, pool key.

## What Changes

- Endpoint baru `GET /v1/realtime?model=<alias>` dengan upgrade
  WebSocket (RFC 6455). Tanpa upgrade → 400.
- Auth sama seperti HTTP (Bearer gateway/virtual key, allowlist
  model, IP guardrail bila terkonfigurasi). Alias wajib dari
  query `model`; tak dikenal → 400 sebelum upgrade.
- **OpenAI-compatible saja** (keputusan operator): deployment
  pertama yang eligible dan dialeknya OpenAI passthrough dipilih
  sekali; satu API key dari pool-nya dipakai untuk **seluruh
  sesi** (sticky per sesi, dinyatakan). Dialek lain tidak
  dilayani di 7d → 400 `realtime_not_supported` bila tak ada
  deployment OpenAI-compatible yang eligible.
- Upstream URL: `{base_url}/v1/realtime?model=<upstream_model>`
  (skema http→ws, https→wss). Header: `Authorization: Bearer <key>`
  dari pool (bukan key klien).
- Frame text/binary diteruskan apa adanya dua arah; tidak ada
  translasi event di 7d. Putus di salah satu sisi menutup sisi
  lain (close normal bila ada).
- Usage: event `response.done` yang membawa `response.usage`
  dicatat sekali per event (prompt/completion/total) dengan
  key_name dari sesi; sesi yang putus tanpa event usage tidak
  mencatat apa pun.
- Permit pool: key terpilih memegang permit-nya selama sesi
  (SelectedKey hidup di task sesi) — konsisten dengan attempt
  HTTP.

## Out of Scope

- Dialek Realtime non-OpenAI (Gemini Live, Azure realtime dengan
  header khusus di luar `api-key` — Azure memakai pola yang sama
  `api-key`? Azure Realtime memakai header `api-key` dan path
  deployment; dinyatakan menyusul, 7d hanya passthrough header
  Bearer OpenAI).
- WebRTC.
- Fallback deployment di tengah sesi (mustahil secara protokol;
  dinyatakan).

## Roadmap & ADR

- Tahap roadmap: Tahap 7 langkah d. Keputusan operator 2026-12-06.
- ADR: ADR-0009 tidak berubah (passthrough, bukan adapter baru).

## Capabilities

### Modified Capabilities

- `proxy-routing`: endpoint Realtime WebSocket.

## Impact

- Kode: `realtime.rs` (baru), `Cargo.toml` (+`tokio-tungstenite`),
  `lib.rs` (route), `proxy.rs` tidak berubah selain routing state.
- Test: e2e dengan fake upstream WS (echo + event usage): auth
  gagal ditolak sebelum upgrade, alias tak dikenal 400, frame
  dua arah sampai, usage tercatat dari `response.done`,
  upstream menolak handshake → 502 terstruktur (bukan upgrade).

## Verification

- [x] `cargo test` hijau
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
