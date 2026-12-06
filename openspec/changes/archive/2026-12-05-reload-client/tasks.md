# Tasks — Reload Memperbarui HTTP Client

## 1. State & swap

- [x] 1.1 `config.rs`: `AppConfig` memegang `client: RwLock<reqwest::Client>`; `AppConfig::new(cfg) -> Result<Arc<AppConfig>, BuildClientError>` membangun pasangan config+client; `client()` snapshot async — verifikasi build + unit existing hijau
- [x] 1.2 `config.rs`: `swap(new_cfg) -> Result<(), BuildClientError>` — build client dulu, gagal → tanpa perubahan; sukses → rebuild pool, tukar config, tukar client — verifikasi unit test (task 3.1)
- [x] 1.3 `state.rs`: hapus field `client`; `SharedState::new(config)` saja — verifikasi semua call-site terkompilasi

## 2. Pemanggil

- [x] 2.1 `proxy.rs`: `forward` membaca snapshot client per attempt dari `state.config.client()` — verifikasi e2e (task 3.2)
- [x] 2.2 `main.rs` + watcher di `config.rs`: tangani `Result` baru (`AppConfig::new`, `swap`); pesan log reload-gagal sudah menampung error client — verifikasi build
- [x] 2.3 `tests/e2e.rs`: harness `app_with_cfg` menyesuaikan konstruksi baru

## 3. Test

- [x] 3.1 Unit `config`: swap ke config dengan proxy URL tidak valid → `Err`, dan config aktif + pool tetap versi lama (assert via snapshot config & pool)
- [x] 3.2 E2E: server jalan dengan upstream A; swap ke config yang menunjuk upstream B (base_url berbeda) — request berikutnya mencapai B tanpa proses restart (bukti swap penuh bekerja di harness nyata); dan swap dengan proxy invalid ditolak, request berikutnya tetap ke B

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (52 unit + 29 e2e)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs naratif (docs/06-config.md batasan reload, docs/11-roadmap.md)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change (specs pindah ke openspec/specs/, proposal+design+tasks ke openspec/changes/archive/).
