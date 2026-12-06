# Proposal — Fondasi Deployment (Skema & Resolusi)

## Why

ADR-0007 memperkenalkan konsep Deployment untuk Tahap 3. Change ini
adalah fondasinya: skema config baru + resolusi alias ke daftar
deployment, **tanpa** mengubah perilaku hari ini. Strategi seleksi dan
circuit breaker menyusul di change berikutnya agar setiap langkah
kecil dan dapat direview sendiri.

## What Changes

- Skema config baru `[models.deployments]`:
  `"alias" = [ { name, base_url, upstream_model, weight, keys?, provider? }, ... ]`
  di samping `[models.aliases]` yang lama.
- Resolusi `alias → Vec<Deployment>`:
  - alias deployments bila didefinisikan (minimal 1 entri);
  - selain itu tepat satu deployment implisit (`base_url` dari
    `[upstream]`, model dari alias map lama, key dari `[[pool.keys]]`
    global, weight 1) — perilaku identik dengan hari ini.
- Validasi: nama deployment unik per alias, base_url non-kosong,
  upstream_model non-kosong, weight ≥ 1 bila ada, keys deployment
  atas namanya sendiri bila ada (secret divalidasi seperti pool global:
  non-kosong, nama unik); alias deployments kosong ditolak.
- Handler memakai resolusi ini untuk memilih deployment pertama yang
  eligible dalam urutan daftar (strategi penuh di change berikutnya) —
  tetapi untuk konfigurasi lama hasilnya identik dengan hari ini.

## Out of Scope

- Strategi LB selain urutan-daftar (weighted/round-robin/priority
  penuh) — change `deployment-selection`.
- Circuit breaker + timeout per deployment — change `deployment-resilience`.

## Roadmap & ADR

- Tahap roadmap: Tahap 3, langkah 1 (fondasi).
- ADR: ADR-0007 (baru, Accepted).

## Capabilities

### Modified Capabilities

- `config`: skema deployments + validasinya.
- `key-pool`: resolusi deployment per alias (implisit lama = satu).

## Impact

- Kode: `gateway/src/config.rs`, `gateway/src/pool.rs` (pool per deployment),
  `gateway/src/proxy.rs` (pemakaian resolusi), test e2e/unit.
- API: tidak ada perubahan untuk config lama.
- Test: unit validasi & resolusi; e2e dua upstream via deployments.

## Verification

- [ ] `cargo test` hijau
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
