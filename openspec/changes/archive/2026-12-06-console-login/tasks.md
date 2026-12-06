# Tasks — Login konsol + share publik

## 1. Session store (auth.rs / config.rs)

- [x] 1.1 `SessionStore` di AppConfig: create/lookup(prune)/destroy, kedaluwarsa 24 jam (ter-cover jalur e2e login/logout; kedaluwarsa murni adalah konstanta TTL yang sama)
- [x] 1.2 `auth.rs`: store + generator token sesi (HTTP/cookie tetap di lib)

## 2. Gerbang + handler (lib.rs)

- [x] 2.1 `gateway/web/login.html`: form token bergaya Ikeda + pesan error generik
- [x] 2.2 Route konsol dibungkus middleware sesi (302 /login?next=…); `/login` publik; `POST /login` (form) → 303 + Set-Cookie HttpOnly; `POST /logout` destroy + expired cookie
- [x] 2.3 Validasi `next`: harus lokal (diawali `/`, bukan `//`, tanpa backslash), selain itu `/` — teruji open-redirect guard

## 3. Share publik

- [x] 3.1 `share.rs`: handle_share_read tanpa auth; audit actor `public`

## 4. Test

- [x] 4.1 E2E: tanpa cookie `/` → 302 /login; POST /login token salah → 401; benar → 303 + cookie dan `/` 200 dengan cookie; logout → `/` kembali 302 (`console_login_gate_and_logout`)
- [x] 4.2 E2E: `/share/{id}` yang valid tanpa auth → 200 (kasus publik di lifecycle test); tak dikenal → 404 (jalur 404 lama); buat share tetap Admin-only (gate Member ter-cover lifecycle test)

## 5. Verifikasi

- [x] 5.1 `cargo test` penuh hijau (104 unit + 83 e2e + golden)
- [x] 5.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 5.3 `cargo fmt --check` bersih
- [x] 5.4 `cargo build --release` berhasil + smoke
- [x] 5.5 Update docs (04 kontrak login/share-publik, 09-security, 11-roadmap, spec)

## Workflow follow-up

- Archive setelah hijau; commit checkpoint.
