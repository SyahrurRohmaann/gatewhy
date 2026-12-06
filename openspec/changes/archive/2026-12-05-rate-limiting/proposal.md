# Proposal — Rate Limiting Per Klien (Tahap 4.2)

## Why

Virtual key memberi identitas, tetapi belum ada yang membatasi laju
pemakaiannya: satu klien dapat membanjiri gateway dan menghabiskan
kuota pool untuk semua orang. Roadmap Tahap 4 poin 2 menuntut rate
limiting per klien/key (RPM/TPM/concurrent) dengan header
`x-ratelimit-*` ala OpenAI.

## What Changes

- Konfigurasi opsional per client key (dan master lewat
  `[auth].rate_limit`):
  `{ requests_per_minute?, tokens_per_minute?, max_concurrency? }`.
  Absen = tak terbatas (perilaku lama).
- Token bucket in-memory per identitas untuk RPM dan TPM;
  semaphore permulaan-attempt untuk concurrent (memakai permit yang
  sama polanya dengan ADR-0008, di level identitas klien).
- Penolakan: `429 rate_limit_exceeded` (envelope penuh) dengan header
  `Retry-After` (detik sampai token tersedia / slot bebas) dan
  `x-ratelimit-limit-*` / `x-ratelimit-remaining-*` pada respons
  yang terlimit maupun yang lolos dengan limit terkonfigurasi.
- TPM dihitung dari usage aktual request yang selesai (record usage
  yang sudah ada), bukan estimasi — bucket TPM dipotong saat record.
  RPM dipotong saat request diterima (setelah auth).

## Out of Scope

- Persistensi bucket lintas restart / multi-instans (Redis) — Tahap 6 cluster.
- Budget/biaya (poin 3) — rate limit adalah laju, bukan uang.

## Roadmap & ADR

- Tahap roadmap: Tahap 4 poin 2.
- ADR terdampak: tidak ada (memakai identitas dari `auth.rs`).

## Capabilities

### Modified Capabilities

- `config`: skema rate limit per client key + master.
- `proxy-routing`: penolakan 429 terstruktur + header x-ratelimit-*.

## Impact

- Kode: modul baru `gateway/src/ratelimit.rs`, `config.rs`, `proxy.rs`.
- API: header baru aditif; status baru 429 untuk klien yang melewati limitnya sendiri.
- Test: unit bucket (isi/kuras/refill deterministik via now terinjeksi), e2e (RPM kecil → request berikutnya 429 dengan header; concurrent 1 → request kedua 429 saat pertama masih berjalan).

## Verification

- [ ] `cargo test` hijau
- [ ] `cargo clippy -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
