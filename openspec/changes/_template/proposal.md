# Proposal — <nama-change>

## Why

<Masalah/kebutuhan. Satu paragraf. Tautkan ke item brief bila ada (docs/02-requirements.md).>

## What Changes

- <Perubahan perilaku yang diminta.>

## Out of Scope

- <Wajib diisi: apa yang sengaja TIDAK dikerjakan change ini.>

## Roadmap & ADR

- Tahap roadmap: <docs/11-roadmap.md tahap berapa>
- ADR terdampak: <ADR-XXXX yang direvisi dan butuh ADR baru — atau "tidak ada">

## Capabilities

### New Capabilities

- `<capability-baru>`: <deskripsi satu baris>

### Modified Capabilities

- `<capability-ada>`: <apa yang berubah perilakunya>

## Impact

- Kode: <modul yang disentuh>
- API: <endpoint/header/error yang berubah, atau "tidak ada perubahan permukaan API">
- Dependensi: <baru/berubah, atau "tidak ada">
- Test: <unit/e2e mana yang ditambah/diubah>

## Verification

- [ ] `cargo test` hijau (unit + e2e)
- [ ] `cargo clippy -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
