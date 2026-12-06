# Proposal — Request ID & Log JSON

## Why

Setiap request saat ini tidak memiliki identitas yang dapat dilacak:
tidak ada ID yang diteruskan ke upstream, tidak ada yang dikembalikan
ke klien, dan event log per-request (termasuk usage dari change
sebelumnya) tidak membawa korelasi apa pun — operator yang menerima
keluhan "request saya gagal" tidak punya cara menyambungkan log gateway
dengan upstream. Roadmap Tahap 1 poin 4 menuntut: request ID digenerate
bila absen, dipropagasi ke upstream + log, dan output log JSON agar
dapat diproses mesin.

## What Changes

- **Request ID per request**: header `X-Request-Id` klien diterima bila
  valid (ASCII printable, ≤ 128 byte); selain itu gateway me-generate
  `req_<32 hex>` dari RNG. ID yang sama dipakai untuk: header respons
  `X-Request-Id`, header `X-Request-Id` ke upstream, dan field
  `request_id` pada span tracing request (otomatis melekat ke semua
  event dalam span, termasuk `completion.usage`).
- **Propagasi terbatas**: hanya header `X-Request-Id` yang diteruskan
  ke upstream (bukan header klien lain — invariant arsitektur tetap).
- **Respons selalu membawa `X-Request-Id`** (termasuk error gateway),
  kecuali jalur yang sudah meneruskan header upstream: bila upstream
  membalas `x-request-id`-nya sendiri pada respons error yang
  diteruskan, nilai upstream tetap menang untuk header itu (perilaku
  passthrough yang sudah ada), sedangkan ID gateway tetap tercatat di log.
- **Log JSON opsional**: `GATEWAY_LOG_FORMAT=json` membuat subscriber
  `tracing` menulis JSON per baris (feature `json` di
  `tracing-subscriber`). Default tetap format teks manusiawi.

## Out of Scope

- Tracing terdistribusi/OpenTelemetry — Tahap 4 poin 8.
- Mengubah field event yang sudah ada selain penambahan `request_id`
  melalui span.

## Roadmap & ADR

- Tahap roadmap: Tahap 1 poin 4.
- ADR terdampak: tidak ada.

## Capabilities

### New Capabilities

- _(tidak ada)_

### Modified Capabilities

- `proxy-routing`: request ID diterima/digenerate, dipropagasi, dan
  dikembalikan; record log per-request berkorelasi via span.

## Impact

- Kode: `gateway/src/lib.rs` (middleware/span + header respons),
  `gateway/src/proxy.rs` (header ke upstream), `gateway/src/main.rs`
  (pilihan format log), `gateway/Cargo.toml` (feature `json`).
- API: respons mendapat header `X-Request-Id`; request upstream
  mendapat header yang sama. Tidak ada perubahan body.
- Dependensi: feature `json` pada `tracing-subscriber` yang sudah ada.
- Test: unit (validasi ID klien, format generate, panjang), e2e
  (upstream mengamati header yang sama dengan respons klien; ID klien
  yang valid dipertahankan; ID klien tidak valid diganti generate).

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
