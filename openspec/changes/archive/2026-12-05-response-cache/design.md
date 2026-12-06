# Design — Cache Exact-Match In-Memory

## Context

`run_attempts` memilih deployment lalu attempt. Cache harus menembak
**sebelum** pemilihan deployment kedua kalinya tidak relevan — kunci
mencakup deployment id, jadi lookup dilakukan per deployment yang
terpilih oleh strategi... kesederhanaan pertama: lookup pada
deployment eligible pertama dari urutan strategi; hit di deployment
mana pun dalam urutan menghentikan attempts (respons tersimpan sudah
ber-model alias yang benar karena disimpan setelah rewrite).

Deterministik: hanya non-streaming. Body yang mengandung field
non-deterministik umum (`seed` absent tidak masalah — upstream
deterministik untuk body identik diasumsikan hanya bila operator
mengaktifkan cache; dinyatakan di docs: aktifkan hanya untuk traffic
yang memang dapat diterima identik).

## Decisions

### 1. Store murni dengan waktu terinjeksi

`ResponseCache { map: DashMap<String, Entry>, order: Mutex<VecDeque<String>> }`,
`get(key, now) -> Option<CachedResponse>` (kedaluwarsa dibuang),
`put(key, resp, now)` dengan TTL dari config; eviksi LRU-like dari
antrean insert saat melebihi `max_entries`.

### 2. Kunci dari body upstream final per deployment

`sha256(path + dep_id + serialized_body_final)`. Body final termasuk
injeksi prompt untuk chat — benar secara semantik: request yang
menghasilkan body upstream yang sama persis yang di-cache.

### 3. Penyimpanan sesudah rewrite

Yang disimpan adalah respons akhir yang akan diterima klien (model
sudah alias). Hit menyajikannya apa adanya + header x-cache.

### 4. Usage pada hit

Record usage dari field `usage` tersimpan (ekstraksi yang sama),
tanpa panggilan upstream. Dinyatakan: hit tercatat sebagai konsumsi
klien meski tanpa beban upstream — inilah yang dimonitor budget.

## Risks / Trade-offs

- Respons yang bergantung waktu (mis. berita) basi sampai TTL:
  operator memilih TTL; dinyatakan.
- Memori dibatasi `max_entries` × ukuran body (dibatasi body_limit).

## Open Questions

Tidak ada.
