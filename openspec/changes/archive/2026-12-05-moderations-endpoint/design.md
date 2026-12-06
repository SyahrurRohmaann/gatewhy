# Design — POST /v1/moderations

## Context

Pola passthrough sudah mapan (embeddings/completions/responses).
Moderations berbeda pada satu titik: `model` bersifat opsional dalam
dialek OpenAI (default `omni-moderation-latest` di server upstream).

## Goals / Non-Goals

**Goals:**
- Memakai ulang `run_attempts` apa adanya.
- Model absen tetap absen; model ada tetap diresolve.

**Non-Goals:**
- Menyuntikkan model default dari gateway (keputusan upstream).

## Decisions

### 1. Resolve alias hanya bila `model` ada

Bila field `model` tidak ada atau kosong → body diteruskan tanpa
menyentuh `model`, `client_alias` untuk log/rewrite adalah string
kosong (relay JSON hanya menulis ulang bila respons punya `model`;
untuk moderations respons memang tidak membawa field itu, jadi
perilaku rewrite no-op secara alami).

Bila `model` ada tetapi tidak dikenal → 400 `unknown_model_alias`
(konsisten dengan endpoint lain).

### 2. Validasi `input` sama dengan embeddings

String atau array string wajib ada.
