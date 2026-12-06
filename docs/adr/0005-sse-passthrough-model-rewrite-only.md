# ADR-0005 — SSE passthrough per baris; transformasi hanya field `model`

- Status: Accepted
- Konteks: Streaming adalah jalur paling rawan bug (chunk terpotong, fragmen
  tool-call, `[DONE]`). Transformasi yang terlalu pintar merusak stream diam-diam.

## Keputusan

Relay SSE dilakukan per baris `data:` dengan parser stateful terhadap batas
chunk TCP (sisa di-carry). Satu-satunya transformasi: menulis ulang field
`model` JSON menjadi alias klien. Baris yang gagal parse, baris non-`data:`,
`[DONE]`, dan seluruh konten `delta` diteruskan byte-for-byte.

## Konsekuensi

- Tool calling streaming, reasoning tokens, dan `usage` dari upstream berfungsi
  tanpa gateway memahaminya.
- Error di tengah stream hari ini berupa pemutusan koneksi (item `Err`
  diteruskan), bukan event error terstruktur — gap tercatat di roadmap tahap 1,
  bukan alasan untuk mulai mem-parse semantik stream.
- Keputusan retry hanya diambil dari status awal, sebelum relay dimulai.
  Setelah byte pertama terkirim, request tidak pernah di-retry.
