# Tasks — Realtime WebSocket proxy (7d)

## 1. Dependensi + handler

- [x] 1.1 `Cargo.toml`: tambah `tokio-tungstenite` (rustls-tls agar satu stack TLS) + `bytes`; `axum` feature `ws`
- [x] 1.2 `realtime.rs`: handler — auth (helper bersama) + allowlist model + allowlist klien per alias, alias dari query, pilih deployment OpenAI pertama eligible + satu key sesi (permit hidup di task), upgrade, connect upstream `{base}/v1/realtime?model=…`, forwarding dua arah + inspeksi `response.done`
- [x] 1.3 `lib.rs`: route `GET /v1/realtime` ke handler modul baru

## 2. Test

- [x] 2.1 E2E: fake upstream WS (accept + echo frame teks + satu event response.done ber-usage): klien menerima echo kedua arah; usage tercatat di store (prompt/completion dari event)
- [x] 2.2 E2E negatif: tanpa auth → 401 sebelum upgrade (dengan header upgrade valid); model tak dikenal → 400; alias hanya deployment non-OpenAI → 400 `realtime_not_supported`; ketiganya tidak pernah handshake ke upstream

## 3. Verifikasi

- [x] 3.1 `cargo test` penuh hijau (101 unit + 79 e2e + golden + live skip)
- [x] 3.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 3.3 `cargo fmt --check` bersih
- [x] 3.4 `cargo build --release` berhasil
- [x] 3.5 Update docs (04-api-contract realtime, 11-roadmap, spec)

## Workflow follow-up

- Archive setelah hijau; 7e (share persisten) menyusul.
