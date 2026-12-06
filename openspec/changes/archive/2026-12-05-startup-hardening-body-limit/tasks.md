# Tasks — Startup Hardening & Body Limit Tunggal

## 1. Implementasi

- [x] 1.1 `lib.rs`: tambah `#![forbid(unsafe_code)]`; hapus `RequestBodyLimitLayer` dan parameter `body_limit` dari `build_router`; verifikasi `cargo build`
- [x] 1.2 `lib.rs`: `BuildClientError` (thiserror) + `build_client -> Result`; hapus dua `expect`; verifikasi unit test proxy invalid (task 2.1)
- [x] 1.3 `config.rs`: `validate()` menolak `body_limit_mb == 0`; verifikasi unit test baru (task 2.2)
- [x] 1.4 `proxy.rs`: `chat_completions` membaca limit dari config aktif (`body_limit_mb * 1024 * 1024`) ke `to_bytes`; verifikasi e2e baru (task 2.3, 2.4)
- [x] 1.5 `main.rs` + `gateway/tests/e2e.rs`: sesuaikan pemanggilan `build_client`/`build_router` ke API baru; verifikasi `cargo test` hijau

## 2. Test

- [x] 2.1 Unit (`lib.rs` tests): proxy URL tidak valid → `Err(InvalidProxyUrl)`, bukan panic
- [x] 2.2 Unit (`config.rs` tests): `body_limit_mb = 0` → `validate()` error
- [x] 2.3 E2E (`e2e.rs`): config dengan limit kecil (mis. body_limit_mb tidak bisa < 1 MiB; gunakan pesan > 1 MiB atau limit via swap) — request yang melebihi limit aktif → 413 `body too large`, fake upstream tidak menerima request apa pun
- [x] 2.4 E2E (`e2e.rs`): setelah `AppConfig::swap` ke config dengan limit lebih besar, request yang sama lolos (bukti limit hidup dari config aktif, bukan statis startup)

## 3. Verifikasi

- [x] 3.1 `cargo test` penuh hijau (39 unit + 13 e2e)
- [x] 3.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 3.3 `cargo fmt --check` bersih
- [x] 3.4 `cargo build --release` berhasil
- [x] 3.5 Update docs naratif yang terdampak (docs/06-config.md, docs/09-security.md, docs/10-testing-quality.md, docs/11-roadmap.md)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change (specs pindah ke openspec/specs/, proposal+design+tasks ke openspec/changes/archive/).
