# Design — Usage Dasar

## Context

`PromptEngine::upstream_body` adalah satu-satunya titik transformasi body
request (rewrite model + injeksi prompt). Relay JSON membaca seluruh body;
relay SSE memproses per baris. Tidak ada pencatatan per-request selain
`warn!` pada kegagalan transport.

## Goals / Non-Goals

**Goals:**
- Upstream streaming selalu diminta mengirim usage akhir.
- Setiap request selesai meninggalkan satu jejak terstruktur yang dapat
  diagregasi nanti (Tahap 4) tanpa mengubah bentuk respons.

**Non-Goals:**
- Store persisten, harga, budget — Tahap 4.
- Request ID — poin 4; event ini disiapkan berbentuk field agar mudah
  ditambah ID pada change berikutnya.

## Decisions

### 1. Injeksi di `PromptEngine::upstream_body`, hanya untuk stream

`upstream_body` saat ini tidak tahu apakah request streaming — deteksi
`stream == true` dilakukan pemanggil dan diteruskan sebagai parameter,
atau helper terpisah `ensure_include_usage(body, is_stream)` dipanggil
pemanggil setelah `upstream_body`. Pilihan: helper terpisah di `prompt.rs`
(dipsakai proxy setelah upstream_body), agar semantik prompt-injection
tetap murni soal messages/model saja.

Aturan: bila `is_stream` dan `stream_options` absen → buat
`{"include_usage": true}`; bila ada tetapi `include_usage` absen → tambahkan
`true`; bila sudah ada (true/false) → jangan ubah. Bila `stream_options`
bukan object → jangan sentuh (forward apa adanya; upstream akan menolak
sendiri bila memang harus).

Alternatif ditolak: selalu menimpa menjadi `true` — melanggar pilihan
eksplisit klien (klien yang menyetel `false` mungkin punya alasan biaya/
kompatibilitas dengan parser lamanya).

### 2. Ekstraksi murni: `extract_usage(&Value) -> Option<Usage>`

Fungsi murni di `prompt.rs` (atau `proxy.rs`): membaca
`prompt_tokens`/`completion_tokens`/`total_tokens` sebagai `u64` opsional.
Total dihitung `prompt + completion` bila `total_tokens` absen tetapi
keduanya ada. Nilai non-numerik diabaikan per-field (tidak gagal).

### 3. Pencatatan di titik selesai relay, dengan konteks key

- Non-streaming: di `relay_json` setelah parse, sebelum body dibangun —
  `info!` dengan field; relay tetap meneruskan bytes asli (rewrite model
  yang sudah ada tidak berubah).
- Streaming: `rewrite_sse` tidak tahu key/alias untuk log — ia hanya
  meneruskan. Pencatatan streaming dilakukan dengan membungkus stream:
  `rewrite_sse` menerima callback/`Arc<Mutex<Option<Usage>>>`? Lebih
  bersih: `rewrite_sse` memakai parameter `on_usage: impl Fn(Usage) +
  Send + Sync + 'static` yang dipanggil dengan usage terakhir saat
  stream selesai normal; `relay_stream` mengisi closure yang me-log
  dengan konteks (alias, upstream model, key name, stream=true).
  Closure dipanggil paling banyak sekali (di akhir stream normal;
  tidak dipanggil saat error/disconnect — request gagal tidak dicatat
  sebagai usage, konsisten dengan "usage hanya untuk request selesai").

Alternatif ditolak:
- *Log dari dalam rewrite_sse*: mencampur tanggung jawab relay teks
  dengan observabilitas request.
- *State bersama via Arc<Mutex<>>*: lebih banyak permukaan race untuk
  hasil yang sama dengan callback akhir-stream.

### 4. Field log mengikuti konvensi yang ada

`tracing` field terstruktur (`key = %value`), nilai numerik sebagai angka,
string tanpa body apa pun. Nama key dipakai (bukan hash, bukan plaintext)
karena nama adalah label operasional yang memang muncul di log hari ini.

## Risks / Trade-offs

- **Upstream yang menolak `stream_options`**: dialek OpenAI-compatible
  modern mendukungnya; upstream lama yang menolak field tak dikenal akan
  membalas 400 — dan karena injeksi hanya terjadi bila klien tidak
  menyetel apa pun, perubahan perilaku ini hanya mengenai klien yang
  streaming tanpa opsi usage. Diterima dan dicatat: operator dapat
  meminta klien menyetel `include_usage: false` secara eksplisit untuk
  opt-out per request.
- **Chunk usage palsu di tengah stream**: hanya chunk *terakhir* yang
  tercatat; chunk yang sama tetap diteruskan ke klien apa adanya.

## Migration / Rollback

- Tidak ada kunci config baru; perilaku mengikuti pemahaman dialek
  OpenAI. Rollback: binary sebelumnya.

## Open Questions

Tidak ada.
