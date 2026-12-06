# Proposal — Guardrails Bertahap (Tahap 4.7)

## Why

Fondasi proteksi sudah tersebar (batas per deployment/key ADR-0008,
secret tidak pernah ter-log ADR-0006, auth per identitas). Yang belum
ada secara terpusat: IP allowlist per klien, security headers pada
semua respons, dan satu tempat scrubbing yang menjamin tidak ada
secret yang lolos ke record apa pun (audit/usage/metrics) di masa depan.
Change ini menutup inventaris guardrails yang dapat dikerjakan tanpa
model eksternal — dan menyatakan dengan jujur yang tidak bisa:
deteksi PII/injection/moderation content-based membutuhkan model atau
daftar aturan eksternal dan **tidak** dikerjakan di sini.

## What Changes

- **IP allowlist per client key**: `allowed_ips` opsional (CIDR IPv4/IPv6
  atau IP tunggal) pada entri client key; alamat klien diambil dari
  koneksi TCP langsung (`ConnectInfo`) — **bukan** header forwarded
  yang bisa dipalsukan, dinyatakan. Di luar daftar → 403 `ip_not_allowed`.
  Master tanpa allowlist = semua IP (perilaku lama).
- **Security headers** pada semua respons gateway: `x-content-type-options: nosniff`,
  `cache-control: no-store`, `referrer-policy: no-referrer`. Ditambahkan
  di titik keluar `route_request` (dan admin/metrics handler tidak
  termasuk — permukaan observability lokal; dinyatakan).
- **Secret scrubbing terpusat**: helper `scrub(s)` mengganti bentuk
  token yang dikenali (`sk-...`, `sk-gw-...`, `Bearer ...`) dengan
  `[REDACTED]`; diterapkan pada jalur masuknya data bebas ke record:
  nama deployment/key dari config tidak pernah berisi secret secara
  konstruksi, tetapi helper ini menjadi satu-satunya pintu untuk
  field teks pada audit/metrics bila suatu saat operator menamakannya
  mirip token. Unit test membuktikan pola-pola utamanya.
- **Batas per key** sudah ada (ADR-0008) — change ini hanya
  mendokumentasikan invetarisnya secara utuh di docs/09.

## Out of Scope

- Deteksi PII/injection/moderation berbasis konten (butuh model/rule eksternal).
- Kepercayaan header `X-Forwarded-For` (sengaja tidak dipakai).

## Roadmap & ADR

- Tahap roadmap: Tahap 4 poin 7.
- ADR terdampak: tidak ada (memperkuat ADR-0006).

## Capabilities

### Modified Capabilities

- `config`: skema `allowed_ips` per client key.
- `proxy-routing`: penegakan IP allowlist + security headers.

## Impact

- Kode: `gateway/src/config.rs`, `gateway/src/proxy.rs` (route_request + ConnectInfo),
  `gateway/src/lib.rs` (ConnectInfo layer), helper scrub di `util.rs`.
- API: header keamanan aditif; 403 baru hanya bila allowlist disetel.
- Test: unit (CIDR matching, scrub), e2e (IP di luar daftar → 403; security headers hadir).

## Verification

- [ ] `cargo test` hijau
- [ ] `cargo clippy -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
