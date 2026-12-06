# Tasks — Policy Per-Model Per-Apikey

## 1. Config

- [x] 1.1 `config.rs`: `Deployment.max_attempts`, `max_concurrency`, `max_context_tokens` opsional; `KeyEntry.max_concurrency` opsional; validasi (>0 bila ada); dibawa ke `ResolvedDeployment` — unit test

## 2. Pool & semaphore

- [x] 2.1 `pool.rs`: semaphore per deployment + per (deployment,key) dibangun saat rebuild; `select_in` hanya memilih yang permit-nya tersedia (`try_acquire_owned`), permit disimpan di `SelectedKey` (RAII) — unit test

## 3. Proxy

- [x] 3.1 `proxy.rs`: steps per deployment dari `max_attempts`; estimasi context diterapkan pada body per-deployment di awal loop deployment (413 `context_too_large` sebelum attempts deployment itu)

## 4. Test

- [x] 4.1 Unit config: nilai 0 pada knob baru ditolak; absen = tak terbatas (None)
- [x] 4.2 Unit pool: key dengan max_concurrency=1 — seleksi kedua sebelum permit lepas = None & tidak available; setelah drop snapshot tersedia lagi
- [x] 4.3 E2E steps: max_attempts=1 dengan upstream selalu 500 → tepat 1 panggilan upstream, respons 500 asli diteruskan
- [x] 4.4 E2E context: max_context_tokens kecil → 413 `context_too_large`, upstream tidak tersentuh

## 5. Verifikasi

- [x] 5.1 `cargo test` penuh hijau (62 unit + 50 e2e + live-skip)
- [x] 5.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 5.3 `cargo fmt --check` bersih
- [x] 5.4 `cargo build --release` berhasil
- [x] 5.5 Update docs (06-config knob baru)

## Workflow follow-up

- Archive setelah hijau.
