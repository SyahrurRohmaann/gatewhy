# ADR-0008 — Policy per-model per-apikey: steps, concurrency, context

- Status: Accepted
- Konteks: Operator mengacu pada prinsip produk sejenis “satu endpoint
  untuk banyak provider” (disebut generik sebagai referensi 9Router oleh
  operator): kunci dikelola per provider, usage dipantau, dan skala
  diatur — bukan pada fitur spesifik satu produk. Kebutuhan konkret
  operator diakui sebagai berikut: fleksibilitas mengatur **jumlah
  step, concurrency, dan batas context window dari setiap model dari
  apikey tertentu**. ADR-0007 sudah memberi identitas deployment+key;
  ADR ini menambahkan knob policy pada kedua identitas itu.

## Keputusan

1. **Steps per deployment.** `max_attempts` opsional per deployment =
   total attempt dalam deployment itu untuk satu request klien
   (minimum 1; default mengikuti `1 + [upstream].max_retries` global).
   Bila deployment pertama menghabiskan attempts-nya, fallback ke
   deployment berikutnya berjalan seperti sebelumnya.

2. **Concurrency per deployment dan per key.** `max_concurrency`
   opsional pada deployment (semaphore in-flight per deployment) dan
   pada entri key (`[[pool.keys]]` maupun keys deployment; semaphore
   in-flight per `(deployment, key)`). Absen/0 = tak terbatas
   (perilaku lama). Key/deployment yang slot-nya penuh tidak eligible
   — semantik yang sama dengan cooldown (eligibility), bukan antrean:
   gateway tidak pernah mengantre diam-diam. Slot dilepas pada report
   hasil attempt maupun saat snapshot dibuang tanpa report.

3. **Context window per deployment (estimasi kasar, dinyatakan).**
   `max_context_tokens` opsional per deployment: estimasi token
   request = `ceil(body_json_chars / 4)`; bila melewati batas →
   `413 context_too_large` sebelum upstream. Ini estimasi kasar yang
   disengaja (tanpa tokenizer/tokenizer-per-model) — cukup untuk
   melindungi deployment berkapasitas kecil dari prompt raksasa, dan
   dinyatakan sebagai estimasi di docs, bukan janji presisi.

4. **Semua knob opsional dengan default = perilaku lama.** Config
   yang ada lolos apa adanya; tidak ada knob wajib baru.

## Konsekuensi

- `select_in` kini juga mempertimbangkan ketersediaan slot concurrency;
  snapshot `SelectedKey` membawa permit yang dilepas otomatis
  (RAII guard), sehingga jalur sukses/gagal/disconnect selalu melepas.
- Estimasi context bersifat satu-arah (menolak yang jelas terlalu
  besar) — bukan pengganti perhitungan token presisi di Tahap 4
  bersama usage store.
- least_busy/lowest_latency (ADR-0007) dapat memakai hitungan
  in-flight yang sama di masa depan tanpa mengubah skema.
