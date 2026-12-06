# Tasks — Fondasi Tenancy & Peran

## 1. Skema & identitas

- [x] 1.1 `config.rs`: `org`/`team`/`role` opsional pada `ClientKeyEntry`; validasi role ∈ {admin, member, viewer}; dibawa ke `auth::ClientIdentity` (`org`, `team`, `role`)
- [x] 1.2 `auth.rs`: `Role` enum berurutan (Master > Admin > Member > Viewer), helper `can_admin_write/can_admin_read/can_usage_read`; master = Role::Master

## 2. Penegakan admin

- [x] 2.1 `admin.rs`: `require_admin(access)` per handler (mutasi: Write=master/admin; list/audit/openapi: Read=+member; usage/pricing GET: UsageRead=+viewer); audit actor = nama identitas hasil autentikasi

## 3. Test

- [x] 3.1 Unit: role tak dikenal ditolak validasi; identitas membawa org/team/role (implisit via alur auth yang ada)
- [x] 3.2 E2E: role admin non-master POST client key → 201; member POST → 403 tetapi GET list → 200; viewer GET usage → 200 tetapi list/mutasi → 403; master penuh. Test admin lama diperbarui ke kontrak read-member

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (77 unit + 60 e2e + live-skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (06-config org/team/role, 11-roadmap Tahap 4 selesai)

## Workflow follow-up

- Archive setelah hijau; SSO/isolasi per-org menyusul bila dibutuhkan.
