# Tasks — Request ID & Log JSON

## 1. Modul request_id

- [x] 1.1 `proxy.rs`: `resolve_request_id(Option<&str>, &mut StdRng) -> String` — validasi (ASCII printable, 1..=128) selain itu generate `req_<32hex>`; verifikasi unit test (task 3.1)

## 2. Integrasi

- [x] 2.1 `proxy.rs` `route_request`: ekstrak header, buat span `request{request_id}` via `.instrument()` (EnteredSpan !Send — tidak ditahan lintas await), jalankan route, tempel `X-Request-Id` pada respons bila belum ada — verifikasi e2e (task 3.3)
- [x] 2.2 `proxy.rs` `ForwardCtx`: field `request_id`; `forward` menyetel header `x-request-id` ke upstream — verifikasi e2e (task 3.3)
- [x] 2.3 `proxy.rs` `UsageLogCtx`: tambah field `request_id`; `record` menyertakannya sebagai field event eksplisit (korelasi streaming tidak bergantung span) — verifikasi inspeksi kode + e2e (task 3.3)
- [x] 2.4 `main.rs` + `Cargo.toml`: feature `json` pada `tracing-subscriber`; pilih layer JSON bila `GATEWAY_LOG_FORMAT=json` — verifikasi build hijau

## 3. Test

- [x] 3.1 Unit: ID valid dipertahankan apa adanya; kosong/whitespace/spasi di tengah/>128/non-ASCII → generate dengan prefiks `req_` + 32 hex; generate tidak pernah kosong dan dua generate berurutan berbeda (probabilistik)
- [x] 3.2 Unit: tidak ada — perilaku header dibuktikan e2e
- [x] 3.3 E2E: (a) tanpa header klien → respons membawa `X-Request-Id` `req_…` dan fake upstream mengamati nilai yang sama; (b) dengan `X-Request-Id: client-abc` valid → nilai itu yang dipakai di respons dan upstream; (c) dengan nilai tidak valid (spasi) → diganti generate dan upstream tidak menerima nilai spasi itu

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (49 unit + 27 e2e)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs naratif (docs/11-roadmap.md, README.md tabel status)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change (specs pindah ke openspec/specs/, proposal+design+tasks ke openspec/changes/archive/).
