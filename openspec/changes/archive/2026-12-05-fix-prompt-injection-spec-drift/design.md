# Design — Fix Prompt-Injection Spec Drift

## Context

Sumber konflik: spec arsip `2026-12-03-ai-gateway-rust` (append) vs kode +
test (insert index 0). Docs pass 2026-12-05 sudah menulis ulang spec aktif
mengikuti kode dan mendokumentasikan drift di `docs/05-prompt-injection.md`.
Yang tersisa adalah formalitas: koreksi itu belum menjadi keputusan
change yang ter-archive.

## Goals / Non-Goals

**Goals:**
- Perilaku teruji (insert index 0) menjadi satu-satunya perilaku formal.
- Jejak drift terdokumentasi sebagai delta, bukan catatan kaki yang
  mudah hilang.

**Non-Goals:**
- Mengubah perilaku kode agar cocok dengan spec lama (append). Arah
  koreksi yang benar adalah spec mengikuti perilaku yang disengaja dan
  teruji: prompt operator sebagai instruksi tertinggi di konteks —
  mendahului system message klien adalah semantik yang diinginkan
  operator, dan test menguncinya.

## Decisions

### 1. Koreksi spec mengikuti kode, bukan sebaliknya

`merge_prompt` sengaja meng-insert di index 0 (komentar di kode:
"highest priority position, ahead of every client message"). Mengubah
kode menjadi append berarti mengubah produk; menulis ulang spec tidak
mengubah apa pun selain rekaman. Alternatif ditolak: append sesuai spec
lama.

## Risks / Trade-offs

- Tidak ada risiko runtime; perubahan murni dokumentasi formal.

## Migration / Rollback

- Tidak ada migrasi. Rollback tidak relevan (tidak ada perubahan kode).

## Open Questions

Tidak ada.
