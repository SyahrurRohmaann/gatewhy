# Proposal — Fondasi Tenancy & Peran (Tahap 4.9)

## Why

Poin terakhir Tahap 4: "Multi-tenancy org→team→user + RBAC + SSO/OIDC —
**terakhir**: jangan mulai dari hierarki, mulai dari key dan datanya."
Key dan datanya kini ada (4.1–4.8). Change ini meletakkan fondasi
hierarkinya tanpa mengarang SSO penuh:

- Field opsional per client key: `org`, `team`, `role`
  (`admin` | `member` | `viewer`, default `member`).
- Master tetap superuser (semua peran).
- Penegakan peran pada Admin API:
  - mutasi (POST/DELETE/PATCH): master atau role `admin` saja;
  - baca (GET list/pricing/usage/audit/openapi): master, `admin`, atau `member`;
  - `viewer`: hanya GET usage/pricing (bukan audit, bukan client-keys list).
- Identitas membawa org/team/role ke record usage dan audit actor.
- SSO/OIDC dinyatakan **belum**: butuh IdP eksternal pilihan operator;
  fondasi identitas per-key adalah titik integrasinya kelak.

## Out of Scope

- Login SSO/OIDC, provisioning pengguna dari IdP.
- Hierarki org/team sebagai entitas tersendiri dengan CRUD-nya
  (field label pada key adalah fondasinya; entitas penuh bila ada
  kebutuhan nyata).

## Roadmap & ADR

- Tahap roadmap: Tahap 4 poin 9 (penutup Tahap 4).
- ADR terdampak: tidak ada (memperluas ADR-0006/0008 secara aditif).

## Capabilities

### Modified Capabilities

- `config`: field org/team/role per client key + validasi peran.
- `proxy-routing`: penegakan peran pada namespace admin.

## Impact

- Kode: `config.rs`, `auth.rs` (identitas membawa peran), `admin.rs` (gerbang peran), `proxy.rs` (record membawa org/team).
- API: client key ber-role admin kini dapat mengelola key anggota org-nya yang sama; viewer/member dibatasi sesuai tabel.
- Test: unit (parse peran), e2e (admin non-master bisa buat key; member ditolak mutasi 403; viewer ditolak client-keys list).

## Verification

- [ ] `cargo test` hijau
- [ ] `cargo clippy -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
