# Tasks — Halaman web lanjutan

## 1. Pola bersama

- [x] 1.1 Stylesheet+script bersama disajikan sebagai aset nyata `/assets/console.css` dan `/assets/console.js` (satu sumber kebenaran tema; halaman Papan Pool tetap mandiri seperti sebelumnya)
- [x] 1.2 Nav antar-halaman konsisten di semua file: RINGKASAN POOL MODEL LOG PENGATURAN — item aktif terinversi per halaman

## 2. Halaman

- [x] 2.1 pool.html — tabel client keys (GET list) + form buat (POST, token_once ditampilkan sekali) + hapus (DELETE, konfirmasi); token admin dari input password per sesi (tidak disimpan); status pool upstream dari /metrics
- [x] 2.2 model.html — alias dari /v1/models (token tab) + request/token agregat dari /metrics
- [x] 2.3 log.html — audit ring dari /_admin/v1/audit (token tab) + usage agregat dari /metrics
- [x] 2.4 settings.html — ringkasan jujur dari metrics/health (tanpa dump config)
- [x] 2.5 providers.html + provider-detail.html + deployments.html — agregat dari gatewhy_pool_keys/circuit/in_flight/latency
- [x] 2.6 profiles.html, semantic.html, realtime.html — penjelas kontrak + data nyata yang tersedia, sisanya dinyatakan sebagai tidak diekspos endpoint
- [x] 2.7 share.html — daftar + buat + cabut + tautan baca (token tab, Admin)

## 3. Route + test

- [x] 3.1 lib.rs: include_str! per file + route GET masing-masing + aset bersama
- [x] 3.2 e2e: semua route 200 text/html memuat GATEWHY; aset css/js terlayani dengan tipe benar

## 4. Gerbang

- [x] 4.1 `cargo test` penuh hijau (104 unit + 82 e2e + golden)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil + smoke lulus (semua route terverifikasi HTTP dari binary berjalan via tools/smoke/web_shot.py)
- [x] 4.5 Update docs (04 kontrak route, roadmap, spec)

## Workflow follow-up

- Commit per gelombang halaman; arsipkan change setelah hijau.
