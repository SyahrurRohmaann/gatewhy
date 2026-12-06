# Tasks — Semantic cache per-client (7c)

## 1. Store (cache.rs)

- [x] 1.1 `SemanticCache`: partisi per (client, alias), vektor ternormalisasi, cosine=dot, lookup ambang terbaik, TTL per entri, eviction insertion-order global; unit test: cosine identik=1, ortogonal=0, nol tak cocok, kedaluwarsa, partisi terisolasi, eviction. Bug ditemukan test saat verifikasi: eviction membuang entri terbaru (LIFO) — diperbaiki membuang tertua

## 2. Config

- [x] 2.1 AliasProfile += `semantic_cache`, `semantic_similarity`, `semantic_ttl_secs`, `embedding_model`; validasi (0 < similarity ≤ 1; ttl ≥ 1; model tak kosong); `SemanticSettings` di AliasOverrides; `AppConfig.semantic_cache` (dari `[cache].max_entries`)

## 3. Teks percakapan (prompt.rs)

- [x] 3.1 `conversation_text`: Some hanya untuk pesan teks murni; label role; pemotongan 8000 char; unit test bentuk lolos/gagal

## 4. Integrasi proxy

- [x] 4.1 Handler chat: sebelum run_attempts — filter (non-stream, tanpa tools) → embed via deployment OpenAI-compatible pertama (pool select, tanpa report) → lookup partisi (identity, alias); hit replay + usage `semantic-cache`; gagal embed → jalur normal
- [x] 4.2 Store setelah sukses non-streaming di run_attempts via `RunAttempts.semantic_store` (partition, vector, ttl); simpan bytes respons final

## 5. Test

- [x] 5.1 E2E hit parafrasa: dua pertanyaan berbeda teks tapi vektor identik dari fake embedding → upstream chat dipanggil sekali; request kedua `x-semantic-cache: HIT`
- [x] 5.2 E2E isolasi: client lain dengan pertanyaan sama → miss (upstream dipanggil lagi); pertanyaan kedua client itu sendiri kemudian hit partisinya sendiri
- [x] 5.3 E2E skip: stream:true tidak pernah embed (dihitung call embedding); embedding upstream 500 → request tetap 200 via jalur normal (test khusus)

## 6. Verifikasi

- [x] 6.1 `cargo test` penuh hijau (99 unit + 76 e2e + golden + live skip; satu ICE rustc transien pada cache incremental golden_azure dibersihkan, satu kegagalan e2e timing sekali jalan)
- [x] 6.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 6.3 `cargo fmt --check` bersih
- [x] 6.4 `cargo build --release` berhasil
- [x] 6.5 Update docs (06-config semantic, 11-roadmap, spec proxy-routing/config)

## Workflow follow-up

- Archive setelah hijau; 7d (Realtime) menyusul.
