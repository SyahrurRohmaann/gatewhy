# Design — Error Envelope Penuh

## Context

Satu helper `json_error(status, msg)` membangun semua error gateway
(19 call-site), dan `json_error_body(status)` membangun body sintetis
untuk respons upstream kosong. Envelope OpenAI untuk error adalah
`{"error": {"message", "type", "param", "code"}}` dengan `param`/`code`
boleh null.

## Goals / Non-Goals

**Goals:**
- Klien dapat bercabang pada `error.code` tanpa mem-parse `message`.
- Param penyebab yang jelas untuk kesalahan request.

**Non-Goals:**
- Menyentuh body upstream passthrough.
- Mengubah teks pesan/status.

## Decisions

### 1. Satu builder envelope, pemetaan eksplisit per call-site

`error_body(message, type, code, param) -> Value` dan
`json_error_with(status, msg, code, param) -> Response`;
`json_error` lama dipertahankan sebagai delegasi dengan code default
dari status (agar call-site yang tidak diubah tetap benar bentuknya):

| Situasi | type | code | param |
|---|---|---|---|
| 404 route tidak dikenal | `invalid_request_error` | `route_not_found` | `null` |
| 401 gateway key salah/absen | `invalid_request_error` | `invalid_api_key` | `null` |
| 413 body terlalu besar | `invalid_request_error` | `payload_too_large` | `null` |
| 400 JSON body tidak valid | `invalid_request_error` | `invalid_json` | `null` |
| 400 messages bukan array | `invalid_request_error` | `missing_messages` | `"messages"` |
| 400 alias tidak dikenal | `invalid_request_error` | `unknown_model_alias` | `"model"` |
| 401 semua key gagal auth (sintetis) | `invalid_request_error` | `upstream_auth_failed` | `null` |
| 503 tidak ada key sehat | `server_error` | `no_healthy_key_available` | `null` |
| 429 sintetis (fallback tanpa last_fail) | `rate_limit_error` | `rate_limit_exceeded` | `null` |
| 502 upstream error/unreachable (sintetis) | `server_error` | `upstream_error` | `null` |
| gagal baca body upstream | `server_error` | `upstream_read_failed` | `null` |
| gagal bangun respons | `server_error` | `response_build_failed` | `null` |

Pemetaan status→(type, code) default hanya untuk fallback
`json_error` lama; titik-titik dengan penyebab spesifik memakai
pemetaan eksplisit di atas.

### 2. `param` selalu hadir (null eksplisit)

Konsisten dengan OpenAI: klien dapat membaca `error.param` tanpa
cek-keberadaan. Untuk body sintetis upstream-kosong, `type` tetap
`upstream_error` dan code mengikuti status bila dikenal, selain itu
`upstream_error`.

## Risks / Trade-offs

- **Klien yang mencocokkan body error secara persis** akan melihat
  field tambahan — penambahan field bersifat aditif dalam kontrak
  JSON yang wajar; teks pesan tidak berubah.

## Migration / Rollback

- Tidak ada migrasi. Rollback: binary sebelumnya (field tambahan hilang).

## Open Questions

Tidak ada.
