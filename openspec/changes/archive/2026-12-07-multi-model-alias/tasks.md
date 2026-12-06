# Tasks — Multi-model alias

## 1. Config + resolusi

- [x] 1.1 `AliasProfile.model_profiles: Option<Vec<String>>`; validasi: tak kosong, tanpa nama kosong/duplikat, semua profil dikenal, konflik dengan `model_profile` ditolak; `model_profile` tunggal kini opsional di skema
- [x] 1.2 `deployments_for`: cabang fan-out setelah deployments eksplisit dan sebelum alias_profiles tunggal — satu deployment sintetis per profil (nama = nama profil), mewarisi override alias yang sama; validasi memeriksa setiap deployment ter-resolve tidak kosong

## 2. Konsol Model

- [x] 2.1 `gateway/web/model.html`: per alias menampilkan daftar upstream model beserta hitungannya dari agregat metrics (alias × upstream_model), dengan label MULTI-MODEL bila >1

## 3. Test

- [x] 3.1 Unit resolusi: fan-out 2 profil lintas provider (urutan, pool_id per profil, override alias seragam), konflik field ditolak, daftar kosong/duplikat/tak dikenal ditolak
- [x] 3.2 E2E dialek campuran: alias = [profil OpenAI (fake 500), profil Anthropic (fake Messages)] strategi priority → request sukses lewat Anthropic dengan respons bentuk OpenAI dan model = alias; header x-api-key membuktikan dialek Anthropic yang dipakai

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (105 unit + 84 e2e + golden)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil + smoke (smoke load sesekali 1–2 error koneksi harness antar-run; dinyatakan di roadmap, bukan regresi)
- [x] 4.5 Update docs (roadmap; kontrak 04 tidak berubah — permukaan API sama)

## Workflow follow-up

- Archive setelah hijau; commit checkpoint.
