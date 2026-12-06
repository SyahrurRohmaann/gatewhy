# Design — Request ID & Log JSON

## Context

Satu handler `route_request` melayani semua path. Header respons
dibangun per-jalur (`build_response` untuk relay, `json_error` untuk
error gateway, JSON langsung untuk models/healthz). `tracing-subscriber`
dikonfigurasi di `main` dengan format default (teks) dan
`EnvFilter`.

## Goals / Non-Goals

**Goals:**
- Setiap request memiliki satu ID stabil yang sama di: respons klien,
  panggilan upstream, dan record log.
- Semua event `tracing` yang terjadi dalam request berkorelasi tanpa
  menyentuh call-site log yang ada.

**Non-Goals:**
- Distribusi tracing (OTel) — Tahap 4.
- Mengubah format default log manusiawi.

## Decisions

### 1. Middleware di `route_request`: span + header respons

`route_request` menjadi satu-satunya titik: ekstrak/buat ID, masukkan
span `request` berfield `request_id` (`.entered()`), jalankan handler,
lalu tempel header `X-Request-Id` pada respons bila belum ada.
Span yang masuk konteks membuat semua `info!/warn!` di dalamnya
(termasuk `completion.usage` dari change usage-basic) otomatis membawa
`request_id` — tanpa mengubah call-site.

Alternatif ditolak:
- *Field manual di setiap call-site log*: rapuh, mudah terlewat.
- *`tower_http::TraceLayer`*: membawa perilaku defaultnya sendiri
  (log per-request polos) dan tidak menjamin propagasi header-ID yang
  sama persis dengan semantik validasi kita.

### 2. Validasi ID klien ketat, generate deterministik-bentuk

Diterima bila: ada, ASCII printable 0x21..=0x7E (tanpa spasi), panjang
1..=128. Selain itu digenerate: `req_` + 32 hex dari 16 byte RNG
(`rand` yang sudah dipakai). Bentuk generate stabil agar mudah
di-grep dan dibedakan dari ID dari luar.

### 3. Propagasi hanya `X-Request-Id`, respons mempertahankan upstream

`forward` menambahkan `.header("x-request-id", <id>)`. ID diteruskan
lewat `ForwardCtx` (field baru `request_id: String` yang sudah
tervalidasi) — bukan dari header request mentah, sehingga nilai tak
valid tidak pernah bocor ke upstream.

Pada respons: middleware hanya menyisipkan header bila handler belum
menyetelnya. Jalur passthrough error yang sudah meneruskan
`x-request-id` upstream tetap memperlihatkan nilai upstream ke klien
(konsisten dengan prinsip transparansi error yang ada), sementara span
log tetap memakai ID gateway.

### 4. Log JSON via env, bukan config

`tracing-subscriber` feature `json` diaktifkan; `main` memilih layer
JSON bila `GATEWAY_LOG_FORMAT=json`, selain itu layer teks seperti
sekarang. Env (bukan TOML) karena format log adalah keputusan
deployment/supervisor, bukan config gateway yang di-hot-reload.
Nilai tak dikenal diperlakukan sebagai teks (tidak gagal start).

## Risks / Trade-offs

- **ID klien berbahaya**: divalidasi ketat (charset + panjang) sebelum
  diteruskan ke upstream maupun dicatat — tidak ada injeksi header/log
  melalui nilai ini.
- **Span menahan ID selama stream**: untuk streaming panjang, span
  `request`entered` hidup sampai `route_request` selesai — untuk Body
  streaming, handler selesai segera (stream ditarik hyper di luar
  handler), sehingga event usage di akhir stream yang dipicu dari
  dalam stream **tidak** berada dalam span yang sama. Konsekuensi:
  `completion.usage` streaming dicatat dari dalam stream dengan
  `request_id` eksplisit sebagai field event (bukan hanya span), agar
  korelasi tetap utuh. Non-streaming dan warn mid-stream tetap
  terkorelasi via span maupun field.

## Migration / Rollback

- Tidak ada kunci config baru. `GATEWAY_LOG_FORMAT` baru bersifat
  opsional. Rollback: binary sebelumnya.

## Open Questions

Tidak ada.
