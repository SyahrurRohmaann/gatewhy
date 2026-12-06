# Tasks — Error Envelope Penuh

## 1. Helper & pemetaan

- [x] 1.1 `proxy.rs`: `error_body(message, type, code, param)` + `json_error_with(...)`; `json_error` mendelegasikan dengan pemetaan default status — verifikasi unit test (task 3.1)
- [x] 1.2 `proxy.rs`: call-site eksplisit untuk auth, body, alias, route, dan fallback sintetis sesuai tabel design — verifikasi e2e (task 3.2)

## 2. Body sintetis upstream

- [x] 2.1 `json_error_body` memakai builder yang sama (type `upstream_error`, code dari status) — verifikasi unit test yang ada tetap hijau + bentuk baru

## 3. Test

- [x] 3.1 Unit: envelope memuat message/type/code/param; param null eksplisit; pemetaan default 401→invalid_api_key, 429→rate_limit_exceeded
- [x] 3.2 E2E: request tanpa gateway key → 401 dengan `code=invalid_api_key`, `param=null`, upstream tidak tersentuh; alias tidak dikenal → `param="model"`

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (53 unit + 30 e2e)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs naratif (docs/04-api-contract.md, docs/02-requirements.md, docs/11-roadmap.md)

## Workflow follow-up

- Setelah implementasi sesuai spec: archive change (specs pindah ke openspec/specs/, proposal+design+tasks ke openspec/changes/archive/).
