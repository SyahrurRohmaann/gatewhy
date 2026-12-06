# Tasks — Guardrails Bertahap

## 1. IP allowlist

- [x] 1.1 `config.rs`: `ClientKeyEntry.allowed_ips: Option<Vec<String>>` + validasi parse CIDR/IP saat load
- [x] 1.2 `util.rs`: `ip_matches` (v4/v6, prefix, normalisasi v4-mapped) + `scrub_secrets` — unit test
- [x] 1.3 `proxy.rs` + `main.rs`: alamat peer dari `ConnectInfo` (extensions, serve dengan connect-info) di `route_request`; setelah auth, allowlist ditegakkan (403 `ip_not_allowed`); tak diketahui + allowlist disetel → 403 fail-closed

## 2. Security headers & scrub

- [x] 2.1 `proxy.rs`: security headers (nosniff/no-store/no-referrer) pada semua respons route_request yang belum memilikinya (termasuk penolakan IP)
- [x] 2.2 `admin.rs`: actor/target audit melewati `scrub_secrets`

## 3. Test

- [x] 3.1 Unit: CIDR v4/v6 match & non-match; IP tunggal; v4-mapped; entri invalid; scrub pola Bearer/sk-/sk-gw-
- [x] 3.2 E2E: client key dengan allowed_ips [127.0.0.0/8] dari loopback TCP nyata → lolos + security headers; [10.0.0.0/8] → 403 `ip_not_allowed` tanpa upstream

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (75 unit + 58 e2e + live-skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (09-security inventaris + batas konten jujur, 06-config allowed_ips, 11-roadmap)

## Workflow follow-up

- Archive setelah hijau; OpenTelemetry (4.8) menyusul.
