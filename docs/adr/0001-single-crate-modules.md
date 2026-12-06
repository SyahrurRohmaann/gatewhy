# ADR-0001 — Satu binary crate dengan modul flat

- Status: Accepted
- Konteks: Greenfield Rust di Windows x86_64-msvc. Scope awal kecil: satu upstream OpenAI-compatible, key pool, alias, prompt injection.

## Keputusan

Satu crate `gateway/` dengan modul flat (`main`, `config`, `pool`, `prompt`,
`proxy`, `health`, `state`, `util`), bukan workspace multi-crate.

Alternatif 11-crate (gaya Vibe Router) ditolak: overkill untuk scope ini,
biaya koordinasi antar-crate lebih besar daripada manfaat seam-nya.

## Konsekuensi

- Tambah fitur = tambah modul di crate yang sama; pecah crate hanya bila seam
  benar-benar terbuka (multi-provider, ADR-0002 direvisi) dan dicatat di ADR baru.
- `lib.rs` mengekspos modul sebagai `pub` agar test integration bisa memakai router.
