# Tasks — Strategi Metrik Nyata (6b)

## 1. Metrik pool + guard

- [x] 1.1 `pool.rs`: map metrik per deployment (in_flight AtomicU64, latency AtomicU64 sentinel MAX); `begin_attempt(dep) -> AttemptGuard` RAII (finish idempoten mencatat EMA alpha 1/8; Drop tanpa finish hanya menurunkan in-flight); `deployment_metrics(dep) -> (u64, Option<u64>)`; rebuild membersihkan; unit test: naik/turun, sampel pertama & EMA, drop tanpa finish, sentinel

## 2. Ordering

- [x] 2.1 `pool.rs`: `order_deployments` menerima slice metrik; `least_busy` sort (in_flight, idx), `lowest_latency` sort (latency.unwrap_or(0), idx); weighted/priority/rr menerima tapi mengabaikan; unit test ketiga strategi + ties + tanpa sampel
- [x] 2.2 `proxy.rs`: baca snapshot metrik untuk deployment eligible (pool_id efektif) dan teruskan ke ordering

## 3. Lifecycle guard di proxy

- [x] 3.1 `proxy.rs`: guard dibuat setelah `select_in` sukses; non-stream `finish()` di titik report outcome (semua outcome); stream: guard dipindahkan ke relay (`relay_stream` + `rewrite_sse` on_usage analog) — finish di akhir normal, drop menutup jalur lain; outcome breaker stream tetap seperti sekarang

## 4. Metrics endpoint

- [x] 4.1 `metrics.rs`: gauge `gatewhy_deployment_in_flight{deployment}` dan `gatewhy_deployment_latency_us{deployment}` (hanya bila ada sampel)

## 5. Test e2e

- [x] 5.1 E2E least_busy: dua deployment, A menahan stream lambat (request 1), request 2 harus diarahkan ke B (bukti: hit upstream B) — server TCP asli, guard hidup selama stream
- [x] 5.2 E2E lowest_latency: A lambat (delay tetap 120ms), B cepat; setelah sampel awal terbentuk, request berikutnya memilih B (hit upstream); metrics endpoint memuat kedua gauge

## 6. Verifikasi

- [x] 6.1 `cargo test` penuh hijau (92 unit + 70 e2e + golden + live skip)
- [x] 6.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 6.3 `cargo fmt --check` bersih
- [x] 6.4 `cargo build --release` berhasil
- [x] 6.5 Update docs (06-config strategi, 11-roadmap, spec key-pool)

## Workflow follow-up

- Archive setelah hijau; 6c (timeout TTFT/idle) menyusul.
