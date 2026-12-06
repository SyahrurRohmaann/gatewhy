# Tasks — Fix Prompt-Injection Spec Drift

## 1. Koreksi

- [x] 1.1 Spec delta `prompt-injection` menyatakan requirement insert-di-index-0 menggantikan append (REMOVED/MODIFIED)
- [x] 1.2 Terapkan delta ke `openspec/specs/prompt-injection/spec.md` (sudah dikoreksi pada docs pass; diverifikasi identik semantik)

## 2. Verifikasi

- [x] 2.1 `cargo test` penuh hijau (39 unit + 13 e2e) — bukti perilaku insert teruji tanpa perubahan kode
- [x] 2.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 2.3 `cargo fmt --check` bersih
- [x] 2.4 `cargo build --release` berhasil
- [x] 2.5 Update docs naratif yang terdampak (docs/11-roadmap.md Tahap 0 ditandai selesai)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change (specs pindah ke openspec/specs/, proposal+design+tasks ke openspec/changes/archive/).
