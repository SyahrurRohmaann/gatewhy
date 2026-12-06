# Design — POST /v1/completions (Legacy)

## Context

Refactor change `embeddings-endpoint` telah mengekstrak loop attempt
bersama (`run_attempts`) dan memparameterkan path upstream. Completions
legacy identik dengan chat kecuali: validasi `prompt` (bukan
`messages`), tanpa injeksi prompt, path `completions`.

## Goals / Non-Goals

**Goals:**
- Memakai ulang seluruh mesin chat (termasuk streaming/usage) dengan
  perbedaan minimal yang terlihat di review.

**Non-Goals:**
- Mengubah perilaku chat.

## Decisions

### 1. Handler passthrough streaming-capable

`completions(req)` meniru struktur embeddings tetapi:
- `is_stream` dibaca dari body (`stream`)
- `ensure_include_usage` diterapkan seperti chat
- validasi `prompt` hadir sebagai string atau array string

### 2. Validasi `prompt` sama ketatnya dengan `input` embeddings

Konsistensi antar-endpoint passthrough: field wajib yang salah bentuk
ditolak di gateway dengan envelope yang sama, sebelum upstream.

## Risks / Trade-offs

- Klien legacy yang mengirim `prompt` sebagai array token-id numerik
  (bentuk lama OpenAI mendukung array integer untuk token) akan ditolak
  gateway. Diterima: bentuk array-string adalah permukaan yang
  didukung; token-id array adalah kasus tepi yang dapat ditambah
  kemudian bila ada kebutuhan nyata.

> Koreksi (change `completions-token-array`): keputusan di atas dicabut.
> Array token-id integer kini diterima dan diteruskan verbatim;
> array campuran tetap ditolak. Lihat
> `openspec/changes/archive/2026-12-05-completions-token-array/`.

## Migration / Rollback

- Aditif. Rollback: binary sebelumnya (404 pada path baru).

## Open Questions

Tidak ada.
