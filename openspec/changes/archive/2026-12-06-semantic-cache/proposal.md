# Proposal — Semantic cache per-client (Tahap 7c)

## Why

Cache eksisting exact-match hanya kena pada body yang identik
byte-per-byte. Operator membutuhkan cache yang mengenali
pertanyaan yang **semantiknya sama** agar tidak memanggil upstream
berulang untuk pertanyaan yang parafrasanya berbeda.

## What Changes

- **Baru, opt-in per alias.** AliasProfile memperoleh:
  - `semantic_cache: Option<bool>` (false/absen = mati, perilaku lama)
  - `semantic_similarity: Option<f64>` (default **0.95**, rentang (0, 1])
  - `semantic_ttl_secs: Option<u64>` (default **3600**; 0 bila disetel ditolak)
  - `embedding_model: Option<String>` — nama model embedding upstream;
    bila absen, embedding di-skip (cache tidak aktif senyap, dinyatakan).
- **Embedding hanya OpenAI-compatible** (keputusan operator):
  `POST {base_url}/v1/embeddings` dengan key dari pool deployment
  OpenAI-compatible yang terpilih — memakai mekanisme pool yang sama,
  tanpa key khusus. Dialek non-OpenAI (anthropic/gemini/bedrock)
  dilewati: semantic cache bersifat no-op untuk mereka (dinyatakan).
- **Isolasi ketat per client** (keputusan operator): kunci partisi =
  `(identity_name, alias)`. Jawaban tidak pernah menyeberang client,
  bahkan untuk alias yang sama. Master adalah satu identitas sendiri.
- **Hanya chat non-streaming teks**: request dengan `stream: true`,
  `tools`, konten non-teks (gambar/file/tool-result), atau multi-turn
  yang tidak dapat direduksi aman → dilewati tanpa error.
  Teks yang di-embed = gabungan pesan `system` (pasca-injeksi) +
  pesan user/assistant terakhir saja? — **Keputusan**: seluruh
  percakapan yang lolos filter teks digabung dengan pemisah baris;
  ini sederhana, deterministik, dan aman untuk FAQ satu-dua turn.
- **Cosine similarity** atas vektor ternormalisasi; ambang per alias.
  Penyimpanan in-memory terbatas (`max_entries` dari `[cache]`),
  TTL per entri dari override alias (fallback TTL cache umum).
- Lookup terjadi **sebelum** pemilihan deployment (di handler chat):
  hit → respons disimpan dikembalikan dengan header
  `x-cache: HIT` dan `x-semantic-cache: HIT`, usage dicatat dengan
  key_name `"semantic-cache"`. Miss → jalur normal; sukses
  non-streaming disimpan setelah relay membaca body.
- Kegagalan embedding (upstream error/timeout/parse) → **skip diam-diam
  ke jalur normal** (tidak pernah menggagalkan request klien).
  Dicatat di log `warn` tanpa isi prompt.

## Out of Scope

- Streaming, tools, multimodal.
- Persistensi lintas restart (in-memory seperti cache eksisting).
- Embedding non-OpenAI dialects; vector DB eksternal.
- Cache lintas client (sengaja ditolak oleh keputusan operator).

## Roadmap & ADR

- Tahap roadmap: Tahap 7 langkah c. Keputusan operator 2026-12-06.
- ADR: tidak ada ADR baru (perluasan cache Tahap 4.6).

## Capabilities

### Modified Capabilities

- `config`: knob semantic cache per alias.
- `proxy-routing`: lookup/store semantic cache per-client untuk chat.

## Impact

- Kode: `cache.rs` (store semantik: cosine, TTL, eviction, partisi), `config.rs` (knob + AppConfig.semantic_cache), `proxy.rs` (embedding call + lookup sebelum attempt + store setelah sukses), `prompt.rs` (ekstraksi teks percakapan).
- Test: unit cosine/TTL/partisi; e2e: pertanyaan parafrasa kena hit (upstream chat hanya dipanggil sekali), client lain tidak melihat hit, streaming/tools dilewati, embedding gagal tetap sukses via jalur normal, ambang 0.95 menolak yang jauh.

## Verification

- [x] `cargo test` hijau
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
