# Proposal — Strategi Metrik Nyata (Tahap 6b)

## Why

Strategi `least_busy` dan `lowest_latency` terdaftar sejak Tahap 3
tetapi berperilaku identik dengan `weighted` karena tidak ada
metrik nyata yang dibacanya (batas yang dinyatakan di ADR-0007 dan
docs/06). Change ini memberi keduanya arti:

- `least_busy`: urutkan deployment eligible berdasarkan jumlah
  attempt **in-flight** saat ini (terendah dulu). Ties → urutan
  daftar (stabil).
- `lowest_latency`: urutkan berdasarkan rata-rata latensi attempt
  (EMA, alpha tetap) terendah dulu; deployment tanpa sampel
  diperlakukan sebagai latensi 0 (paling menarik — eksplorasi
  awal) — dinyatakan.

Kedua strategi tetap **health-aware** (eligible = punya key
available & circuit tertutup) dan tetap menjadi *ordering* untuk
fallback loop yang sudah ada — bukan pemilih tunggal.

## What Changes

- `PoolState` memperoleh metrik per deployment:
  - `in_flight: DashMap<String, AtomicU64>` — dinaikkan di
    `select_in` sukses, diturunkan tepat sekali saat attempt
    selesai (RAII guard `AttemptGuard` yang dipegang proxy selama
    satu attempt, termasuk stream relay sampai stream selesai —
    lihat design.md untuk cara stream menahan guard).
  - `latency_ema: DashMap<String, AtomicU64>` (milidetik,
    x1000 presisi mikro? — **keputusan**: simpan mikrodetik u64)
    diperbarui saat attempt selesai dengan durasi attempt
    (mulai di `select_in`… — waktu mulai dicatat guard saat
    dibuat; selesai saat guard drop pertama kali melaporkan
    outcome-nya lewat `report_*`).
- API baru pool:
  - `pool.begin_attempt(dep_id) -> AttemptGuard` (dipanggil proxy
    tepat setelah `select_in` sukses; guard menaikkan in-flight,
    dan `finish(outcome)` mencatat latensi + menurunkan).
  - Semantik drop tanpa `finish` (jalur panic/disconnect tak
    terduga): in-flight tetap diturunkan (RAII), latensi tidak
    dicatat (tidak ada outcome jujur untuk dicatat).
  - `pool.deployment_metrics(dep_id) -> (in_flight: u64, latency_us: Option<u64>)`
    untuk ordering + metrics endpoint.
- `order_deployments` menerima metrik: signature baru
  `order_deployments(strategy, weights, rr_start, metrics, rng)`
  dengan `metrics: &[(u64 /*in_flight*/, Option<u64> /*latency_us*/)]`
  sejajar dengan `weights`. Untuk `weighted`/`priority`/
  `round_robin` metrik diabaikan. `least_busy`: sort stabil by
  `(in_flight, index)`. `lowest_latency`: sort stabil by
  `(latency_us.unwrap_or(0), index)`.
- Pencatatan latensi di proxy: durasi diukur dari segera setelah
  `select_in` (guard dibuat) sampai outcome attempt diketahui:
  - Sukses non-stream: sampai relay selesai membaca body
    (`relay_json_translated` internal) — praktisnya sampai
    `forward` mengembalikan `Success`. Untuk stream: latensi
    dicatat saat stream selesai normal (guard hidup sampai relay
    stream selesai — guard dipindahkan ke dalam body stream
    wrapper di relay).
  - RateLimited/AuthFailed/Retryable/FailFast: dicatat juga
    (latensi masih latensi; kegagalan cepat ≠ lambat — dinyatakan:
    EMA mencatat semua attempt yang selesai dengan outcome eksplisit).
  - Cache HIT: tidak ada attempt upstream → tidak ada sampel
    (guard memang tidak dibuat di jalur cache).
- Metrics endpoint: gauge baru `gatewhy_deployment_in_flight` dan
  `gatewhy_deployment_latency_us` (hanya deployment dengan sampel)
  per deployment_id.

## Out of Scope

- Estimasi kapasitas per deployment (in-flight *relatif* terhadap
  `max_concurrency`): `least_busy` memakai hitungan absolut —
  dinyatakan; deployment dengan cap lebih besar tidak dinormalisasi.
- Persistensi metrik (in-memory seperti breaker state; rebuild
  me-reset — konsisten dengan state pool lain).

## Roadmap & ADR

- Tahap roadmap: Tahap 6 langkah b (mengangkat batas Tahap 3/4).
- ADR: ADR-0007 tidak berubah (strategi sudah terdaftar; makna
  kini terpenuhi).

## Capabilities

### Modified Capabilities

- `proxy-routing`: strategi `least_busy`/`lowest_latency` memakai metrik nyata.

## Impact

- Kode: `pool.rs` (metrik + guard + ordering), `proxy.rs` (guard lifecycle + passing metrics), `metrics.rs` (gauge baru).
- Test: unit ordering dengan metrik; e2e dua deployment — `least_busy` menghindari deployment sibuk (stream lambat di dep A → request berikut diarahkan ke dep B), `lowest_latency` memilih dep berlatensi EMA lebih rendah; metrics endpoint memuat gauge baru.

## Verification

- [x] `cargo test` hijau
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
