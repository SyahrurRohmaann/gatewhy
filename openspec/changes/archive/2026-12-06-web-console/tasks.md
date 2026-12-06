# Tasks — Web console Papan Pool

## 1. Aset + route

- [x] 1.1 `gateway/web/index.html`: turunan design/index.html (CSS sama persis) dengan data hidup: strip dari /healthz + pool sehat dari /metrics, tabel pool dari gatewhy_pool_keys, panel model dari gatewhy_requests_total, footer jujur (data asli proses ini)
- [x] 1.2 `lib.rs`: route `GET /` → Html(include_str!); e2e: GET / 200 text/html memuat GATEWHY

## 2. Verifikasi visual

- [x] 2.1 Screenshot desktop+mobile via impeccable shot (file langsung) — tidak ada tabrakan teks baru; section baru memakai komponen yang sama

## 3. Gerbang

- [x] 3.1 `cargo test` penuh hijau (104 unit + 81 e2e + golden; dua run penuh berturut-turut)
- [x] 3.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 3.3 `cargo fmt --check` bersih
- [x] 3.4 `cargo build --release` berhasil + smoke lulus
- [x] 3.5 Update docs (04 kontrak route /, 11-roadmap frontend, DESIGN.md status)

## Workflow follow-up

- Commit sebagai checkpoint frontend pertama; halaman berikutnya menyusul.
