# 08 — Streaming (SSE)

Spec formal: bagian "Streaming proxy passthrough" di
`openspec/specs/proxy-routing/spec.md`.

## Desain dua tahap

### Tahap 1 — keputusan sebelum stream mulai

`forward` hanya memutuskan retry/rotasi/fail-fast berdasarkan **status awal**
(upstream sudah mengirim header). Begitu status 2xx dan request klien
`stream: true`, `relay_stream` dipanggil dan sejak titik itu **tidak ada jalan
balik**: tidak ada retry, tidak ada rotasi key. Ini invariant keras — data
parsial yang sudah dilihat klien tidak bisa "dibatalkan" dengan mengganti
upstream.

### Tahap 2 — relay per baris

`rewrite_sse` (`proxy.rs`, `async-stream`):

1. Chunk `Bytes` dari reqwest diteruskan segera setelah diproses per baris —
   tidak menunggu event lengkap, tidak menunggu seluruh body.
2. **Parser stateful terhadap batas chunk TCP:** byte sisa tanpa `\n` di-carry
   (`carried`) ke chunk berikutnya. Event SSE yang terpotong di tengah chunk
   jaringan utuh kembali. Bila carry menumpuk > 1 MiB tanpa newline (upstream
   rusak/tidak wajar), ia di-flush apa adanya supaya memori tidak meledak.
3. Per baris yang berawalan `data:`: payload di-trim, dicoba parse JSON.
   - Berhasil & punya field `model` → tulis ulang `model` = alias klien,
     serialisasi ulang (`data: {...}\n`).
   - Gagal parse / tidak punya `model` / bukan `data:` (komentar `:`,
     `event:`, baris kosong, `[DONE]`) → **diteruskan byte-for-byte**.
4. **Heartbeat**: setiap penarikan chunk dibatasi
   `tokio::time::timeout(stream_heartbeat_secs)`; bila upstream diam
   melewati interval itu, gateway menyuntikkan komentar SSE `: ping\n\n`
   (diabaikan parser standar) — tidak pernah event `data:`.
5. Error item stream upstream → satu event terakhir
   `data: {"error":{"message":"upstream stream interrupted","type":"upstream_error"}}`
   lalu stream ditutup **tanpa** `[DONE]` (respons tidak selesai normal).
6. Sisa carry tanpa newline di-flush apa adanya saat stream berakhir
   normal.

Transformasi totalnya hanya satu: field `model`. Isi `delta`, `tool_calls`
fragmen, `usage`, `finish_reason` — semua verbatim ke klien. Itulah sebab
tool calling streaming dan reasoning tokens "berfungsi" tanpa gateway tahu
apa pun tentangnya. (Sejak change `usage-basic`, gateway *membaca* field
`usage` untuk pencatatan — pembacaan tidak mengubah apa yang diteruskan.)

## Usage dasar

- Request streaming: bila klien tidak menyetel
  `stream_options.include_usage`, gateway menyetelnya `true` pada body
  upstream. Nilai eksplisit klien — termasuk `false` sebagai opt-out —
  tidak pernah ditimpa. Request non-streaming tidak disentuh.
- Ekstraksi: non-streaming dari field `usage` JSON respons; streaming
  dari chunk data terakhir yang membawanya. Total dihitung
  `prompt + completion` bila `total_tokens` absen.
- Pencatatan: tepat satu event `tracing::info!` `"completion.usage"` per
  request yang selesai normal, berfield `model`, `upstream_model`,
  `key_name`, `stream`, `status`, `prompt_tokens`, `completion_tokens`,
  `total_tokens`. Tidak ada body/prompt/secret yang pernah masuk event
  ini. Request yang gagal/disconnect tidak dicatat sebagai usage.

## Yang sudah ada (change `streaming-hardening`) dan yang belum

| Item | Status |
|---|---|
| Heartbeat `: ping` | ✅ `tokio::time::timeout` per penarikan chunk; interval `[upstream].stream_heartbeat_secs` (default 15) |
| `X-Accel-Buffering: no` | ✅ pada setiap respons streaming |
| Cancel saat disconnect | ✅ teruji e2e (`streaming_disconnect_cancels_upstream_work`): drop body klien membatalkan pekerjaan upstream secara teramati |
| Event error SSE terstruktur | ✅ satu event `data: {"error":...}` terminal, tanpa `[DONE]` palsu |
| Fragmen tool_calls verbatim | ✅ teruji e2e (`streaming_tool_call_fragments_pass_verbatim`): reassembling arguments dari chunk yang di-relay menghasilkan string asli |
| `usage` | ✅ (change `usage-basic`, poin 3 tahap 1): streaming tanpa pilihan klien secara eksplisit mendapat `stream_options.include_usage: true`; usage chunk terakhir diekstraksi dan dicatat sebagai satu event `tracing` terstruktur per request selesai. Persistensi/biaya tetap Tahap 4 |
| Backpressure teruji ❌ | Mengikuti pull axum/reqwest, tetapi tidak ada load test — otomatisasi tahap 1 poin 10 |

## Aturan wajib setiap perubahan streaming

1. Jangan pernah `collect()` / buffer seluruh body stream. Per-baris adalah
   satuan maksimum transformasi.
2. Chunk yang tidak bisa diparse **wajib** diteruskan utuh. Normalisasi diam-diam
   adalah bug: ia menyembunyikan kerusakan upstream dan merusak SDK klien.
3. Jangan parse JSON parsial: fragmen argumen tool-call, `data:` terpotong, dan
   `[DONE]` bukan JSON — semuanya diteruskan apa adanya.
4. Jangan menambah jeda/interval sendiri di jalur chunk (tidak ada
   `sleep` per chunk) selain heartbeat yang disepakati di spec.
5. Test streaming wajib mencakup: chunk terpotong di tengah event, chunk
   malformed, `[DONE]`, heartbeat, error mid-stream, fragmen tool-call,
   dan disconnect klien. Test yang ada hari ini di `gateway/tests/e2e.rs`:
   `stream_relays_and_rewrites_model`,
   `sse_malformed_chunk_passthrough_preserved`,
   `streaming_response_has_no_buffering_header`,
   `streaming_heartbeat_when_upstream_silent`,
   `streaming_mid_stream_error_becomes_structured_event`,
   `streaming_tool_call_fragments_pass_verbatim`,
   `streaming_disconnect_cancels_upstream_work`.
