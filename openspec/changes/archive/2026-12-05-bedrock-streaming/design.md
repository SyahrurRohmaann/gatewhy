# Design — Streaming Bedrock (framing event-stream)

## Context

Relay SSE (`rewrite_sse`) saat ini: input byte stream → carry per
baris teks → per baris `data:` diterjemahkan/diteruskan → output
SSE teks. Heartbeat per-wait, usage sekali di akhir normal, error
transport = satu event terminal terstruktur.

Framing AWS event-stream adalah protokol biner dengan frame
self-delimiting (length di prelude), jadi decoder tidak butuh
carry per baris — cukup buffer yang menunggu ≥12 byte prelude lalu
frame utuh sesuai `total_length`.

## Decisions

### 1. Codec di modul `provider/eventstream.rs`

- `crc32_ieee(bytes) -> u32` (tabel 256 entri digenerate const;
  polynomial 0xEDB88320, init/xorout 0xFFFFFFFF — CRC-32/ISO-HDLC,
  sama dengan yang dipakai AWS).
- `encode_frame(headers, payload) -> Vec<u8>` (hanya untuk test +
  fixture; adapter produksi tidak pernah encode).
- `Decoder::feed(&[u8]) -> Result<Vec<Frame>, DecodeError>` +
  `finish() -> Result<(), DecodeError>` (sisa byte tak lengkap di
  akhir stream = error, kecuali buffer kosong).
- `Frame { headers: Vec<(String, HeaderValue)>, payload: Vec<u8> }`
  dengan `HeaderValue::{Bool, Int32, Int64, Bytes, String}` —
  decoder membaca semua tipe dalam spesifikasi publik agar
  forward-compatible; translator hanya membaca yang dikenal.
- Batas pengaman: `total_length` < 16 atau > 16 MiB → error
  (melindungi dari frame sampah yang mengunci buffer selamanya).

### 2. Trait framed translator

`Provider::framed_translator(&self) -> Option<Box<dyn FramedTranslator>>`
default `None`. `FramedTranslator::translate(&mut self, frame: &Frame) -> Option<Value>`
dengan kontrak yang sama seperti `StreamTranslatorTrait`, plus
satu nilai khusus: `Some(Value::Object({"error": …}))` sebagai
chunk terminal — relay **tidak** menambahkan `[DONE]` sesudahnya
dan mengakhiri relay (exception mid-stream). Bedrock translator
memakainya untuk event exception; translator teks tidak
menggunakannya.

### 3. Relay mode framed

Cabang baru di dalam `rewrite_sse` (nama dipertahankan; stream
input tetap byte stream apa pun framing-nya):
- buffer biner `carried` yang sama, tetapi diparsing per frame
  (bukan per baris) saat mode == Framed.
- untuk tiap frame utuh: panggil translator; `Some(chunk)` →
  serialisasi `data: {chunk}\n\n` (dengan rewrite model seperti
  mode translated); `Some(error-chunk)` → yield sekali lalu break
  (tanpa `[DONE]`, `finished_normally = false`); `None` → lewati.
- usage diekstrak dari chunk hasil translasi seperti biasa.
- heartbeat, cancel-on-disconnect, dan error transport tidak
  berubah karena semuanya berada di level tunggu-byte berikutnya.
- akhir normal: relay menutup translated/framed stream dengan
  `[DONE]` (prinsip 5d), kecuali sentinel/error sudah terkirim.
- `DecodeError` di tengah stream → diperlakukan seperti error
  transport: satu event error terminal terstruktur, break.

### 4. Translator Bedrock stream

State: `started` (sudah emit chunk pembuka?), model dari config?
— translator tidak punya akses config; model pada chunk diisi
`null` awal lalu relay menimpanya dengan alias seperti biasa
(pola Gemini). `id`: tidak ada id stabil di Converse stream —
`null` (dinyatakan, sama seperti non-streaming tanpa requestId).

- `messageStart` → chunk delta `{}` (tanpa role/content) — sama
  bentuknya dengan chunk pembuka Anthropic.
- `contentBlockStart` → None (tidak ada teks).
- `contentBlockDelta` dengan `delta.text` → chunk delta konten.
  Delta non-text (toolUse dst.) → None (5e/6a scope: text only).
- `messageStop` → chunk penutup: `finish_reason` dari `stopReason`
  (mapping 5e), usage dari `additionalMetrics` bila ada
  (`{inputTokenCount, outputTokenCount}` → prompt/completion/total).
- `metadata` → bila `metrics`/`usage` ada → chunk usage-only
  (delta kosong, finish null) — extractor relay menangkapnya.
- `:message-type == "exception"` (atau event-type berakhiran
  `Exception`) → chunk error terminal
  `{"error":{"message":"<exception message dari payload atau nama event>","type":"upstream_error"}}`.

Payload frame adalah JSON (content-type application/json) —
translator mem-parse `frame.payload` sebagai JSON; payload tak
terparse → None (dilewati, bukan error: event tak dikenal aman).

### 5. URL & signing stream

`{base_url}/model/{enc}/converse-stream`; canonical URI mengikuti
URL; signer yang sama (5e). BedrockProvider memilih URL berdasarkan
`stream` pada body asal, pola Anthropic 5b/Gemini 5d.

## Risks / Trade-offs

- Decoder adalah kode protokol baru: mitigasi = vektor CRC
  independen (dihitung dengan Python `zlib.crc32` yang
  ekuivalen IEEE) + round-trip + kasus potongan tengah +
  golden hasil terjemahan, bukan bytes.
- Frame raksasa dari upstream jahat dibatasi 16 MiB (deklarasi).
- Exception chunk mengakhiri stream tanpa `[DONE]` — disengaja
  (konsisten dengan error terminal mid-stream yang sudah ada).
