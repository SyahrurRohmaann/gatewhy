# ADR-0009 — Provider adapter & translasi wire-format

- Status: Accepted
- Merevisi: ADR-0002 (terbatas pada keputusan wire-format poin 2), ADR-0007 poin 6
- Konteks: ADR-0002 mengunci gateway hanya pada dialek OpenAI dan
  mensyaratkan ADR baru + golden-file tests sebelum translasi format
  pertama. Fondasi deployment (ADR-0007) kini memberi identitas
  per-deployment termasuk field `provider` yang sebelumnya hanya label.

## Keputusan

1. **Revisi terbatas ADR-0002.** Gateway boleh menerjemahkan wire-format
   **per-deployment** melalui adapter terdaftar, dipilih dari field
   `provider` deployment: `anthropic`, `azure`, `gemini`, `bedrock`.
   Nilai lain/absen berarti passthrough OpenAI-compatible seperti
   sebelumnya. Translasi tidak pernah dilakukan inline di `proxy.rs` —
   selalu lewat trait `Provider`.

2. **Trait `Provider` sebagai satu-satunya tempat translasi.**
   Adapter bertanggung jawab atas: URL + headers upstream (termasuk
   skema auth khas provider: `x-api-key` Anthropic, `api-key` Azure,
   `x-goog-api-key` Gemini, SigV4 Bedrock), translasi body request,
   translasi respons non-streaming, dan translasi event streaming.
   Loop attempt/pool/breaker/relay tidak berubah.

3. **Golden-file discipline adalah syarat, bukan pelengkap.**
   Setiap adapter wajib memiliki golden tests (pasangan JSON
   request/response/stream yang diketahui benar) yang hijau sebelum
   adapter boleh dipilih konfigurasi produksi. Golden disimpan di
   `gateway/tests/golden/<provider>/` dan dijalankan oleh suite biasa.

4. **Permukaan Anthropic native.** `POST /v1/messages` gateway dilayani
   untuk deployment `provider = "anthropic"` (translasi minimal:
   teruskan dengan auth anthropic). Endpoint OpenAI kita yang menunjuk
   deployment anthropic diterjemahkan dua arah. Urutan: non-streaming
   dulu, lalu streaming.

5. **Yang tidak termasuk:** translasi multi-langkah antar-format
   non-OpenAI (Anthropic→Gemini langsung), embeddings lintas provider
   selain passthrough dialeknya masing-masing, dan Realtime.

## Konsekuensi

- ADR-0002 tetap berlaku untuk semua deployment tanpa `provider`
  yang dikenal — mayoritas instalasi tidak berubah perilakunya.
- Setiap adapter baru adalah change terpisah dengan golden tests-nya
  sendiri; contract test SDK resmi menyusul setelah Anthropic live
  (roadmap Tahap 5).
- Field tak dikenal dalam dialek asal diteruskan bila adapter dapat
  memetakannya tanpa kehilangan semantik; yang tidak terpetakan
  dinyatakan di design change masing-masing, bukan diam-diam dibuang.
