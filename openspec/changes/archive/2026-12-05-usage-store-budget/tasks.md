# Tasks — Usage Store, Harga, Biaya & Budget

## 1. Skema & store

- [x] 1.1 `config.rs`: `[pricing]` map (`ModelPrice`), `budget_usd_micro` per client key & `[auth]` master; validasi budget ≥ 1 bila ada
- [x] 1.2 `usage.rs`: `UsageStore` (agregat per (client,alias,upstream) + ring 1024 event), `cost_for` dengan ceil per komponen — unit test

## 2. Integrasi

- [x] 2.1 `config.rs`: `AppConfig.usage_store` (Arc) dipertahankan melewati swap; `budget_for(identity)`
- [x] 2.2 `proxy.rs`: gerbang budget di awal `run_attempts` → 429 `budget_exceeded` + header `x-budget-*`; `UsageLogCtx.record` menulis ke store (biaya dari pricing snapshot)

## 3. Test

- [x] 3.1 Unit usage: biaya termasuk ceil; tak terharga = 0 & priced=false; agregat bertambah per identitas
- [x] 3.2 E2E budget: budget = biaya tepat 1 request → request kedua 429 `budget_exceeded`, upstream hanya menerima 1 panggilan
- [x] 3.3 E2E tanpa pricing/budget: perilaku lama persis (suite lama hijau)

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (69 unit + 54 e2e + live-skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (06-config pricing/budget, 11-roadmap)

## Workflow follow-up

- Archive setelah hijau; metrics 4.4 membaca store ini.
