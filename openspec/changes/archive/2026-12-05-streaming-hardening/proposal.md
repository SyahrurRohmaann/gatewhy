# Proposal — Streaming Hardening

## Why

Relay SSE hari ini benar secara semantik (per-baris, carry antar-chunk,
rewrite `model` saja) tetapi rapuh secara operasional — persis gap yang
dicatat docs/08: (1) koneksiupstream yang diam lama dapat diputus LB/proxy
di tengah respons karena tidak ada heartbeat; (2) di belakang nginx, SSE
dapat ter-buffer tanpa `X-Accel-Buffering: no` sehingga token muncul
melonjak-lonjak; (3) perilaku cancel saat klien disconnect hanya implisit
dari drop body — tidak ada jaminan deterministik dan tidak ada test-nya,
padahal token upstream yang terbuang adalah biaya nyata; (4) error
tengah-stream berakhir sebagai koneksi putus tanpa body error yang valid
untuk SDK klien. Roadmap Tahap 1 poin 2 menuntut keempatnya + test
fragmen tool-call.

## What Changes

- **Heartbeat SSE**: bila upstream diam > `[upstream].stream_heartbeat_secs`
  (default 15), gateway menyuntikkan komentar SSE `: ping\n\n` ke klien.
  Komentar SSE diabaikan parser event standar, termasuk SDK OpenAI.
- **`X-Accel-Buffering: no`** pada setiap respons streaming.
- **Error mid-stream terstruktur**: bila item stream upstream error di
  tengah relay, gateway mengirim satu event terakhir
  `data: {"error":{"message":"upstream stream interrupted","type":"upstream_error"}}`
  lalu menutup stream (tanpa `[DONE]` palsu), alih-alih error item mentah.
- **Cancel deterministik**: pola pull stream dibungkus sehingga drop klien
  menghentikan penarikan chunk upstream secara eksplisit dan teruji
  (upstream handler yang dibatalkan dapat mengamati pembatalan).
- **Test fragmen tool-call**: e2e dengan chunk `tool_calls` terfragmentasi
  membuktikan fragmen diteruskan verbatim (di luar field `model`).

## Out of Scope

- Pencatatan `usage` dari stream (poin 3 tahap 1, change terpisah).
- Timeout TTFT/idle per model (roadmap tahap 3).
- Mengubah semantik rewrite (tetap hanya field `model`).

## Roadmap & ADR

- Tahap roadmap: Tahap 1 poin 2.
- ADR terdampak: tidak ada (memperkuat ADR-0005: rewrite tetap hanya
  `model`; heartbeat adalah komentar, bukan transformasi data).

## Capabilities

### New Capabilities

- _(tidak ada)_

### Modified Capabilities

- `proxy-routing`: heartbeat, header anti-buffering, event error
  mid-stream, semantik cancel saat disconnect.
- `config`: kunci baru `[upstream].stream_heartbeat_secs` (default 15, ≥ 1).

## Impact

- Kode: `gateway/src/config.rs`, `gateway/src/proxy.rs`, `gateway/tests/e2e.rs`.
- API: respons streaming mendapat header `X-Accel-Buffering: no` dan
  komentar heartbeat `: ping` saat upstream diam; permukaan lain sama.
- Dependensi: tidak ada baru (`tokio::time` sudah tersedia).
- Test: unit (interval heartbeat sebagai fungsi murni penjadwalan tidak
  mudah di-unit secara deterministik — dibuktikan via e2e dengan interval
  kecil), e2e (header ada; heartbeat muncul saat upstream lambat;
  disconnect klien membatalkan handler upstream; fragmen tool_calls utuh).

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
