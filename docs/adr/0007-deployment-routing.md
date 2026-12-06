# ADR-0007 — Deployment & strategi routing

- Status: Accepted
- Merevisi: ADR-0002 (sebagian — lihat Konteks), ADR-0003 (diperluas, tidak diganti)
- Konteks: Gateway kini melayani satu upstream bersama untuk semua alias.
  Operator yang mengumpulkan banyak sumber model (banyak provider,
  banyak akun) membutuhkan: satu alias dapat diteruskan ke **banyak**
  deployment upstream (base_url/provider/model berbeda) dengan
  pembagian trafik dan fallback, tanpa menggandakan pool per provider
  dan tanpa cabang strategi di dalam `pool.select` lama (syarat
  roadmap Tahap 3).

## Keputusan

1. **Konsep `Deployment`.** Satu deployment adalah satu target upstream
   untuk sebuah alias: `{ name, base_url, upstream_model, weight,
   keys[], strategy?, timeout overrides? }`. Alias lama
   (`[models.aliases] "a" = "m"`) tetap valid dan berarti tepat satu
   deployment implisit ke `[upstream]` global dengan pool global —
   **kompatibilitas penuh**: config yang ada tidak berubah arti.
   Bentuk baru `[models.deployments]` (alias → daftar deployment)
   adalah tambahan aditif.

2. **Seleksi dua tahap, pool tidak berubah.** Pemilih deployment
   (lapisan baru) memilih **deployment** untuk alias; di dalamnya,
   mekanisme snapshot+report ADR-0003 yang sudah ada memilih **key**.
   `pool.select` tetap murni soal key di dalam satu pool — strategi
   baru tidak pernah menjadi cabang di sana.

3. **Strategi LB per model-group**: `weighted` (default; generalisasi
   weighted-random yang ada ke level deployment), `round_robin`,
   `priority` (fallback chain: urutan daftar = prioritas). `least_busy`
   dan `lowest_latency` terdaftar sebagai strategi yang valid di config
   tetapi berperilaku `weighted` sampai metrik in-flight/latency
   Tahap 4 tersedia — dinyatakan eksplisit di docs agar tidak menjadi
   setengah fitur diam-diam. Semua strategi **health-aware**: deployment
   yang semua key-nya cooldown/retire atau sirkuitnya terbuka dilewati.

4. **Circuit breaker per deployment.** Kegagalan beruntun (5xx/transport)
   membuka sirkuit deployment untuk jendela singkat; probe berkala
   (menggunakan ticker health yang sudah ada) menutupnya kembali.
   Cooldown per-key (ADR-0003) tidak berubah.

5. **Timeout per deployment** diterapkan sebagai timeout per-request
   reqwest (`RequestBuilder::timeout`) dari override opsional per
   deployment, bukan rebuild client per deployment. TTFT/idle stream
   timeout dinyatakan sebagai batas yang diketahui (butuh deadline
   level-stream; di luar cakupan Tahap 3 awal).

6. **ADR-0002 tetap berlaku untuk wire-format**: deployment hanya boleh
   menunjuk upstream OpenAI-compatible. Field `provider` pada deployment
   adalah label routing/observabilitas, bukan adapter format — sampai
   ADR baru merevisi ADR-0002 untuk translasi format (Tahap 5).

## Konsekuensi

- Config lama lolos apa adanya; perilaku default identik (satu
  deployment implisit, weighted-random antar key global).
- `report` diperluas membawa identitas deployment agar circuit breaker
  dan strategi health-aware dapat mencatat hasil per deployment;
  snapshot+report (ADR-0003) tetap pola satu-satunya.
- Urutan pengerjaan Tahap 3: fondasi skema → seleksi/strategi →
  circuit breaker + timeout per deployment. Masing-masing satu
  OpenSpec change dengan test sendiri.
