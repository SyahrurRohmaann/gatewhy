# Proposal — Cache Exact-Match In-Memory (Tahap 4.6)

## Why

Request deterministik yang sama berulang membakar kuota upstream dan
latensi. Cache exact-match (memori dulu; Redis menyusul di cluster)
menghindarinya dengan aman: hanya respons non-streaming 2xx yang
disimpan, hanya untuk request yang secara deterministik identik.

## What Changes

- Konfigurasi opsional `[cache] { enabled = false, ttl_secs = 300, max_entries = 1024 }`
  (default mati — perilaku lama persis).
- Kunci cache: SHA-256 dari body upstream final + path + deployment id.
  Hanya non-streaming; hanya respons 2xx disimpan (status, header
  terfilter, body final dengan model yang sudah ditulis ulang ke alias).
- Hit: respons disajikan dari cache dengan header `x-cache: HIT`
  (miss: `x-cache: MISS` bila cache aktif). Usage dari hit dicatat
  dengan tokens dari respons tersimpan tanpa panggilan upstream baru
  — dinyatakan eksplisit: hit tetap tercatat di usage store.
- TTL per entri dari config; eviksi LRU sederhana (urutan insert);
  swap/reload mempertahankan cache (seperti usage store).

## Out of Scope

- Semantic cache, cache streaming, Redis/cluster (Tahap 6).
- Caching respons error.

## Roadmap & ADR

- Tahap roadmap: Tahap 4 poin 6.
- ADR terdampak: tidak ada.

## Capabilities

### Modified Capabilities

- `config`: skema `[cache]`.
- `proxy-routing`: penyajian dari cache sebelum attempt (setelah auth/allowlist/validasi body final).

## Impact

- Kode: modul baru `gateway/src/cache.rs`, `config.rs`, `proxy.rs`.
- API: header `x-cache` aditif bila cache aktif.
- Test: e2e (request kedua identik → upstream menerima 1 panggilan, header HIT; request berbeda → MISS; TTL tidak diuji waktu-nyata penuh — unit store memakai now terinjeksi).

## Verification

- [ ] `cargo test` hijau
- [ ] `cargo clippy -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
