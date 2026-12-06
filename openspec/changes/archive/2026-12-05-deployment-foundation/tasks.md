# Tasks — Fondasi Deployment

## 1. Skema & validasi config

- [x] 1.1 `config.rs`: `Deployment` struct (name, base_url, upstream_model, weight=1, provider?, keys?) + `[models.deployments]` map; resolusi `deployments_for(alias) -> Vec<ResolvedDeployment>` (eksplisit atau implisit-global); validasi penuh
- [x] 1.2 `config.rs`: resolusi `env:` juga menjangkau keys per deployment

## 2. Pool per deployment

- [x] 2.1 `pool.rs`: map per deployment id; `select_in(deployment)`, `report_in(deployment, ...)`; deployment implisit selalu ada — verifikasi seluruh test pool lama tetap hijau

## 3. Handler

- [x] 3.1 `proxy.rs`: pilih deployment pertama yang eligible dari resolusi (urutan daftar); forward memakai base_url+model+pool deployment itu; paths yang ada tidak berubah perilaku untuk config lama

## 4. Test

- [x] 4.1 Unit config: deployments kosong ditolak; nama duplikat ditolak; weight 0 ditolak; key kosong ditolak; resolusi implisit = perilaku lama
- [x] 4.2 E2E: dua upstream berbeda untuk satu alias — deployment pertama selalu 500, request yang sama berakhir sukses di deployment kedua dalam satu request

## 5. Verifikasi

- [x] 5.1 `cargo test` penuh hijau (55 unit + 46 e2e + live-skip)
- [x] 5.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 5.3 `cargo fmt --check` bersih
- [x] 5.4 `cargo build --release` berhasil
- [ ] 5.5 Update docs (06-config skema baru, 03-architecture, 11-roadmap)
  (06 + 11 selesai; 03-architecture seam deployment-selection menyusul di change berikutnya.)

## Workflow follow-up

- Archive setelah hijau; strategi seleksi penuh di change `deployment-selection`.
