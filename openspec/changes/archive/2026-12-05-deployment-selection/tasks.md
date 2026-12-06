# Tasks — Strategi Seleksi Deployment

## 1. Config & pemilih

- [x] 1.1 `config.rs`: `[models.strategies]` map alias→string; enum `SelectionStrategy { Weighted, RoundRobin, Priority, LeastBusy, LowestLatency }` + parse; validasi nilai dikenal — unit test
- [x] 1.2 `pool.rs`: fungsi murni `order_deployments(strategy, eligible_weights, rng, rr_start) -> Vec<usize>` + counter RR per alias di PoolState (`next_rr_ticket`) — unit test

## 2. Integrasi loop

- [x] 2.1 `proxy.rs`: `RunAttempts` membawa strategi alias; loop luar memakai urutan dari pemilih atas deployment yang eligible (pool has_available); sisanya (attempt/backoff/surfacing) tidak berubah

## 3. Test

- [x] 3.1 Unit config: strategi tak dikenal ditolak; semua nama dikenal diterima
- [x] 3.2 Unit pemilih: RR berputar 0,1,0,1…; priority = urutan daftar; weighted seeded menyebar sesuai bobot kasar; least_busy berperilaku weighted (dinyatakan)
- [x] 3.3 E2E RR: dua deployment sehat menyebar dalam 6 request (keduanya ≥1, selisih ≤2)
- [x] 3.4 E2E priority tidak berubah: test fondasi dikunci ke `priority` agar deterministik di bawah default weighted

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (57 unit + 47 e2e + live-skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (06-config strategi, 11-roadmap; 03-architecture menyusul di resiliensi)

## Workflow follow-up

- Archive setelah hijau; circuit breaker menyusul di `deployment-resilience`.
