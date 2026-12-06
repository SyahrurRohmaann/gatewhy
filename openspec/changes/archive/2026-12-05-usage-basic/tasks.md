# Tasks — Usage Dasar

## 1. Helper murni

- [x] 1.1 `prompt.rs`: `Usage` struct + `extract_usage(&Value) -> Option<Usage>` (prompt/completion/total; total dihitung bila absen) — verifikasi unit test (task 3.1)
- [x] 1.2 `prompt.rs`: `ensure_include_usage(body: &mut Value, is_stream: bool)` — verifikasi unit test (task 3.2)

## 2. Integrasi proxy

- [x] 2.1 `proxy.rs` `chat_completions`: setelah `upstream_body`, panggil `ensure_include_usage(&mut upstream_body, is_stream)` — verifikasi e2e (task 3.4)
- [x] 2.2 `proxy.rs` `relay_json`: ekstraksi usage dari body respons + satu `info!` terstruktur (model, upstream_model, key_name, stream=false, status, token fields) — verifikasi e2e (task 3.5)
- [x] 2.3 `proxy.rs` `rewrite_sse`: parameter callback usage dipanggil sekali dengan usage terakhir saat stream selesai normal; `relay_stream` mengisi closure pencatat (stream=true) — verifikasi e2e (task 3.4)

## 3. Test

- [x] 3.1 Unit `prompt`: ekstraksi — lengkap; total absen dihitung; field non-numerik diabaikan; tanpa `usage` → None
- [x] 3.2 Unit `prompt`: injeksi — stream+tanpa opsi → ditambah true; stream+output kosong object → ditambah; sudah false → tetap false; non-stream → tidak berubah; `stream_options` non-object → tidak disentuh
- [x] 3.3 Unit `proxy` (bila ekstraksi di proxy): tidak ada — ekstraksi tinggal di prompt.rs (bukti unit di 3.1 cukup)
- [x] 3.4 E2E streaming: klien tidak menyetel include_usage → fake upstream mengamati `stream_options.include_usage == true` pada body yang diterimanya; chunk usage terakhir mencapai klien utuh
- [x] 3.5 E2E non-streaming: respons upstream dengan `usage` diteruskan ke klien termasuk field usage; model tetap ditulis ulang ke alias
- [x] 3.6 E2E opt-out: klien menyetel `stream_options: {"include_usage": false}` → upstream mengamati false (tidak ditimpa)

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (48 unit + 24 e2e)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs naratif (docs/08-streaming.md, docs/11-roadmap.md)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change (specs pindah ke openspec/specs/, proposal+design+tasks ke openspec/changes/archive/).
