# Design — Array Token-Id untuk Prompt Completions

## Context

Validasi bersama `has_text_input` (change audit Tahap 2) menerima
string/array-string untuk embeddings, completions, moderations.
Dialek legacy completions juga menerima array token-id integer —
bentuk yang dipakai SDK lama dan beberapa klien yang menangani sendiri
tokenisasi.

## Decisions

### 1. Helper khusus `has_completion_prompt`

Menerima: string non-kosong; array non-kosong yang **seluruhnya**
string; array non-kosong yang **seluruhnya** integer (`Value::Number`
yang `as_u64` atau integer negatif? Token id tidak pernah negatif —
diterima hanya `as_u64` (non-negatif) agar bentuk tak masuk akal
ditolak). Campuran string+angka tetap ditolak.

### 2. Tetap tanpa injeksi/semantik

Gateway tidak men-decode token; array diteruskan verbatim.

## Risks / Trade-offs

- Array integer raksasa di dalam batas body — sudah tertangani batas
  body yang ada; tidak ada risiko baru.

## Open Questions

Tidak ada.
