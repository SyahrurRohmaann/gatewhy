# Proposal — Usage Dasar

## Why

Gateway saat ini tidak mencatat usage sama sekali: respons streaming tanpa
`stream_options.include_usage` dari klien sering tidak membawa angka token,
dan angka yang ada pun tidak pernah dibaca. Padahal roadmap Tahap 1 poin 3
menuntut fondasi usage dasar, dan Tahap 4 (usage store + biaya + budget)
tidak bisa dimulai tanpa data yang mengalir. Change ini memasang pipa
paling kecil yang benar: pastikan upstream diminta mengirim usage,
ekstraksi angkanya di relay, dan catat sebagai event `tracing` terstruktur
satu baris per request selesai.

## What Changes

- **Injeksi `include_usage`**: untuk request streaming, bila klien tidak
  menyetel `stream_options.include_usage`, gateway menyetelnya `true` pada
  body upstream. Nilai eksplisit klien (termasuk `false`) tidak diubah.
  Request non-streaming tidak disentuh (usage selalu disertakan upstream
  OpenAI-compatible untuk non-streaming).
- **Ekstraksi usage**:
  - Non-streaming: baca field `usage` dari JSON respons sebelum relay.
  - Streaming: ingat field `usage` dari chunk data terakhir yang
    membawanya selama relay; saat stream selesai normal, catat.
- **Pencatatan terstruktur**: satu event `tracing::info!` per request
  selesai dengan field: `model` (alias klien), `upstream_model`,
  `key_name`, `stream`, `status`, `prompt_tokens`, `completion_tokens`,
  `total_tokens` (bila tersedia). Tidak ada body/prompt/key yang pernah
  masuk ke event ini.

## Out of Scope

- Persistensi usage (DB/store) dan harga/biaya — Tahap 4 poin 3.
- Request ID dan format log JSON — poin 4 tahap 1, change berikutnya.
  (Event `info!` dengan field terstruktur tetap dapat difilter/diubah
  formatenya nanti oleh subscriber.)
- Mengubah respons ke klien dengan cara apa pun (usage yang sudah ada
  diteruskan verbatim seperti sebelumnya).

## Roadmap & ADR

- Tahap roadmap: Tahap 1 poin 3.
- ADR terdampak: tidak ada.

## Capabilities

### New Capabilities

- _(tidak ada)_

### Modified Capabilities

- `proxy-routing`: injeksi `stream_options.include_usage` untuk streaming;
  ekstraksi + pencatatan usage per request selesai.

## Impact

- Kode: `gateway/src/proxy.rs`, `gateway/src/prompt.rs` (helper injeksi +
  ekstraksi murni), `gateway/tests/e2e.rs`.
- API: body upstream untuk streaming kini dapat membawa
  `stream_options.include_usage: true` tambahan; respons klien tidak
  berubah bentuk.
- Dependensi: tidak ada baru.
- Test: unit (injeksi hanya saat absen, tidak menimpa nilai klien;
  ekstraksi dari Value), e2e (streaming: upstream mengamati
  `include_usage: true` dan chunk usage terakhir mencapai klien;
  non-streaming: usage diteruskan dan tidak ada field yang hilang).

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
