# Proposal — Fix Prompt-Injection Spec Drift

## Why

Spec formal `prompt-injection` (hasil archive `2026-12-03-ai-gateway-rust`)
menyatakan operator prompt **di-append** ke system message pertama klien.
Kode (`prompt.rs::merge_prompt`) dan test-nya sejak awal melakukan **insert
sebagai system message baru di index 0**, di atas semua pesan klien. Pada
docs pass 2026-12-05 spec aktif sudah ditulis ulang mengikuti kode, tetapi
koreksi itu belum pernah melewati change formal — drift-nya tercatat sebagai
catatan kaki, bukan keputusan. Change ini menutup Tahap 0 roadmap dengan
jalan yang benar: delta eksplisit dari perilaku spec lama ke perilaku
teruji, lalu archive.

## What Changes

- Requirement "Operator prompt merged into system message" (append) diganti
  requirement "Operator prompt inserted at index zero" (insert baru),
  sesuai `merge_prompt` dan test `operator_prompt_sits_at_index_zero_above_client_system`.
- Behavior kode tidak berubah sama sekali; `openspec/specs/prompt-injection/spec.md`
  yang sudah dikoreksi pada docs pass menjadi hasil formal change ini.

## Out of Scope

- Perubahan perilaku injeksi apa pun (scope per-alias, prompt kosong,
  endpoint non-chat sudah benar di spec aktif).
- Inisialisasi Git repository (tindak lanjut terpisah, bukan prasyarat change ini).

## Roadmap & ADR

- Tahap roadmap: Tahap 0 — bereskan drift.
- ADR terdampak: tidak ada.

## Capabilities

### New Capabilities

- _(tidak ada)_

### Modified Capabilities

- `prompt-injection`: requirement append → insert di index 0.

## Impact

- Kode: tidak ada.
- API: tidak ada.
- Dependensi: tidak ada.
- Test: test yang sudah ada menjadi bukti; tidak ada test baru (perilaku
  tidak berubah) — diverifikasi dengan `cargo test` hijau penuh.

## Verification

- [x] `cargo test` hijau (unit + e2e)
- [x] `cargo clippy --all-targets -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
