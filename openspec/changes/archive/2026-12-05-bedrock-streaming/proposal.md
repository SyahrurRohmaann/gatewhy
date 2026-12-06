# Proposal — Streaming Bedrock (Tahap 6a)

## Why

Tahap 5e sengaja menolak `stream: true` ke deployment Bedrock:
streaming Bedrock memakai framing biner AWS event-stream
(length-prefixed, prelude dengan CRC32, payload JSON per frame),
bukan SSE teks. Relay SSE saat ini (`rewrite_sse`) bekerja per baris
`data:` teks sehingga framing biner tidak muat di dalamnya. Change
ini mengangkat batas itu: decoder framing biner + translator
Converse stream di atas relay yang sama.

## What Changes

- Codec framing event-stream AWS (`provider/bedrock.rs` atau modul
  baru `provider/eventstream.rs`):
  - Frame: `total_length: u32 BE | headers_length: u32 BE | prelude_crc: u32 | headers | payload | message_crc: u32`.
  - Prelude CRC = CRC32 (IEEE) atas 8 byte pertama; message CRC =
    CRC32 atas seluruh frame kecuali 4 byte terakhir.
  - Headers format: `name_len: u8 | name | value_type: u8 | value`
    (tipe yang didukung decoder: 0=bool true, 1=bool false, 4=int32,
    5=int64, 6=byte array, 7=string, 8=byte blob… — decoder cukup
    membaca field yang dibutuhkan adapter: `:event-type`,
    `:message-type`, `:content-type`, `x-amzn-*`).
  - Decoder inkremental: `feed(bytes) -> Vec<Frame>` menangani
    batas chunk arbitrer; frame korup (CRC mismatch / panjang tak
    masuk akal) → error terstruktur sekali (relay mengakhiri stream
    dengan event error yang sudah ada), bukan panic.
- Adapter Bedrock streaming:
  - URL `/model/{modelId}/converse-stream`, signing SigV4 sama
    (payload hash atas body yang sama persis).
  - `supports_streaming() = true`; event `:event-type` =
    `messageStart` | `contentBlockDelta` (`delta.text`) |
    `messageStop` (stopReason + `additionalMetrics` berisi usage)
    | `metadata` (usage juga dapat muncul di sini) |
    `internalServerException`/`throttlingException`/…
  - `BedrockStreamTranslator`: `messageStart` → chunk pembuka
    (delta role kosong), `contentBlockDelta` → chunk delta teks,
    `messageStop` → chunk penutup (`finish_reason` terpetakan +
    usage dari `additionalMetrics` bila ada), `metadata` → chunk
    usage-only bila belum ada; exception event → `None` lalu relay
    mengakhiri dengan error — **keputusan**: exception di tengah
    stream diteruskan sebagai chunk error OpenAI
    (`{"error": {...}}` ala pola SSE terminal error yang ada) oleh
    translator lewat jalur normalnya? — Dirancang di design.md:
    translator mengembalikan `Some(json!({"error": …}))` PERSIS
    seperti baris terminal error relay, dan relay menutup setelahnya
    (tanpa `[DONE]`).
- Relay: mode baru `SseMode::Framed(Box<dyn FramedTranslator>)`
  yang mem-parsing framing biner dari byte stream upstream
  (carry antar-chunk biner, bukan baris teks), menerjemahkan tiap
  frame lewat translator, heartbeat tetap per-wait, error transport
  tetap event terminal terstruktur. Invariant docs/08 yang lain
  (usage tercatat sekali hanya pada akhir normal, disconnect =
  cancel) berlaku sama.
- Golden biner: fixture frame yang dibangun oleh encoder test
  (direkam sebagai bytes hex di file golden? — dinyatakan: golden
  test membangun frame dengan encoder di modul yang sama dan
  mengunci *hasil terjemahan*, bukan bytes mentah; encoder sendiri
  diuji round-trip + CRC melawan vektor yang dihitung independen).

## Out of Scope

- Rekonstruksi body dari potongan frame yang hilang (upstream
  korup → error terminal, selesai).
- Endpoint Bedrock non-Converse streaming.

## Roadmap & ADR

- Tahap roadmap: Tahap 6 langkah a (batas 5e diangkat).
- ADR: ADR-0009 (tidak berubah); catatan framing masuk roadmap.

## Capabilities

### Modified Capabilities

- `proxy-routing`: streaming ke deployment Bedrock dilayani lewat dekoding framing event-stream + translasi Converse.

## Impact

- Kode: `provider/eventstream.rs` (baru: CRC32, encoder/decoder), `provider/bedrock.rs` (translator + URL stream), `proxy.rs` (SseMode::Framed + cabang relay), `provider/mod.rs` (trait framed opsional).
- Test: unit codec (round-trip, CRC vektor, frame terpotong di tengah, CRC korup); golden stream bedrock (events→chunks); e2e fake Bedrock converse-stream dengan framing asli.

## Verification

- [x] `cargo test` hijau (termasuk codec + golden stream biner)
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
