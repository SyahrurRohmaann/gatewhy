# Tasks — Prometheus /metrics + /ready

## 1. Modul metrics

- [x] 1.1 `metrics.rs`: render teks Prometheus dari snapshot store+pool (escaping label, urutan deterministik) + handler `metrics_handler`/`ready_handler` — unit test render
- [x] 1.2 `pool.rs`: accessor `circuit_open(dep_id)`; `lib.rs`: route `/metrics` + `/ready` langsung ke handler metrics (di luar route_request)

## 2. Test

- [x] 2.1 Unit render: counter token/cost muncul dengan label benar; escaping quote/backslash pada label; readiness mencerminkan pool (unit), e2e /ready 200 saat sehat
- [x] 2.2 E2E metrics: setelah satu request sukses, `/metrics` memuat counter + gauge pool/circuit

## 3. Verifikasi

- [x] 3.1 `cargo test` penuh hijau (71 unit + 55 e2e + live-skip)
- [x] 3.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 3.3 `cargo fmt --check` bersih
- [x] 3.4 `cargo build --release` berhasil
- [x] 3.5 Update docs (04-api-contract endpoint baru, 11-roadmap)

## Workflow follow-up

- Archive setelah hijau; Admin API (4.5) memakai store yang sama.
