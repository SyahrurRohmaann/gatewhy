# Design — Semantic cache per-client

## Context

Exact cache bekerja per deployment di dalam `run_attempts`
setelah body final dibangun. Semantic cache secara konseptual
berbeda: ia adalah properti **alias + client**, dan harus
dilihat sebelum deployment dipilih agar hit tidak membayar
biaya ordering/attempt apa pun. Embedding membutuhkan satu
key dari pool — deployment OpenAI-compatible pertama yang
eligible untuk alias tersebut dipakai apa adanya (tanpa
attempt guard: embedding adalah panggilan internal kecil,
bukan attempt request klien; kegagalannya tidak dihukum).

## Decisions

### 1. Store baru `SemanticCache` di `cache.rs`

```rust
pub struct SemanticEntry { vector: Vec<f32> (L2-normalized), response: CachedResponse, stored_at: Instant, ttl: Duration }
pub struct SemanticCache { entries: DashMap<String, Vec<SemanticEntry>>, order: Mutex<VecDeque<String>>, max_entries: usize }
```

- Partition key: `"{client}\u{1f}{alias}"`.
- `lookup(partition, query: &[f32], threshold: f64, now) -> Option<CachedResponse>`
  — hit terbaik di atas ambang; entri kedaluwarsa dibuang saat teramati.
- `put(partition, vector, response, ttl)` — eviction insertion-order global.
- Cosine atas vektor yang sudah dinormalisasi = dot product;
  vektor query dinormalisasi saat lookup, vektor simpan saat put.
  Vektor nol → tidak pernah cocok (dot = 0 < ambang).

### 2. Konfigurasi embedding per alias

AliasProfile: `semantic_cache`, `semantic_similarity`,
`semantic_ttl_secs`, `embedding_model`. Resolved ke
`AliasOverrides` (`semantic: Option<SemanticSettings>` — None bila
cache mati). Validasi: similarity ∈ (0, 1], ttl ≥ 1 bila disetel,
embedding_model tak kosong bila disetel.

### 3. Alur di handler chat

Setelah validasi + resolusi deployment, sebelum `run_attempts`:

1. Bila settings aktif untuk alias ini (dari deployment pertama —
   overrides seragam per alias) dan request lolos filter
   (non-stream, tanpa tools, semua konten teks):
   `text = conversation_text(messages)` (setelah injeksi? — injeksi
   terjadi di build_body per deployment; untuk embedding dipakai
   pesan klien apa adanya + prompt operator global bila injeksi
   alias aktif… — **disederhanakan**: teks = pesan klien mentah;
   prompt operator tidak ikut. Dinyatakan: injeksi yang aktif
   untuk alias membuat teks embedding kurang lengkap, tetapi
   konsisten antar-request pada alias yang sama).
2. Embed via deployment OpenAI-compatible pertama pada daftar
   ter-resolve (pool select biasa; key tidak di-report).
   Gagal embedding → lanjut jalur normal.
3. Lookup di partition `(identity_name, alias)`. Hit → replay
   seperti exact-cache hit (usage dicatat, `x-cache: HIT` +
   `x-semantic-cache: HIT`), return.
4. Miss → jalur normal. Pada sukses non-streaming, vektor query
   (bila embedding berhasil) disimpan bersama body respons
   (bytes yang sama persis dengan yang dikirim ke klien).

### 4. conversation_text (prompt.rs)

`pub fn conversation_text(messages: &[Value]) -> Option<String>` —
Some hanya bila setiap pesan ber-role dikenal dengan content
string atau semua-parts-text; None untuk bentuk lain (tool
messages, parts non-text, content absen pada assistant tool-call).
Bergabung dengan `\n`, diawali label role agar “user: …” ≠
“assistant: …” secara embedding.

### 5. Batas ukuran

Embedding text dipotong pada 8000 karakter (upstream embeddings
punya batas token sendiri; pemotongan kasar dinyatakan) — hanya
mempengaruhi kualitas match, tidak pernah menggagalkan request.
