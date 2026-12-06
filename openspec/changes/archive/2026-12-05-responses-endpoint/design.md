# Design — POST /v1/responses

## Context

Pola handler passthrough sudah mapan dari embeddings (validasi+tanpa
injeksi) dan completions (streaming+usage). Responses menggabungkan
keduanya: validasi `input`, streaming SSE, tanpa injeksi.

## Goals / Non-Goals

**Goals:**
- Memakai ulang `run_attempts` apa adanya dengan path `responses`.
- `instructions` klien diteruskan byte-per-field apa adanya.

**Non-Goals:**
- Translasi antar-dialek.

## Decisions

### 1. Validasi `input` menerima string|array|object

Responses API menerima `input` sebagai string, array item pesan, atau
objek. Gateway hanya memeriksa **keberadaan** field (bukan isinya):
absen total → 400 `missing_input`; bentuk salah diserahkan ke upstream
seperti prinsip passthrough yang sudah ada.

### 2. Streaming memakai rewrite_sse yang sama

Event Responses (`response.output_text.delta` dst.) adalah baris
`data:` JSON dengan field `model` hanya di sebagian event; yang tidak
punya `model` diteruskan verbatim oleh logika lama. Event terminal
membawa `response.usage` — ekstraksi usage saat ini membaca field
`usage` di level atas chunk; untuk Responses usage berada di
`response.usage`. Ekstraksi diperluas membaca `response.usage` sebagai
fallback (murni penambahan, tidak mengubah perilaku chat).
