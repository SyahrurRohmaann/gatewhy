# 10 — Testing & kualitas

## Yang ada hari ini

| Lapisan | Isi | Perintah |
|---|---|---|
| Unit (inline `#[cfg(test)]`) | `config` (validasi, alias/inject, proxy parse, swap+reset), `pool` (distribusi weighted ±, cooldown tangga, retire, probe), `prompt` (insert index-0, no-op kosong, rewrite balik), `proxy` (bentuk error, filter hop-by-hop) | `cargo test` |
| E2E (fake upstream in-process) | 11 test di `gateway/tests/e2e.rs`: healthz tanpa auth, 401 tanpa key, alias tak dikenal, merge prompt + rewrite alias terlihat upstream, models list, models butuh auth, relay SSE + rewrite per chunk, chunk malformed utuh, rotasi saat 429, fail-fast 400 tanpa rotasi, 503 saat pool habis | `cargo test` |

Prinsip test suite saat ini: **tidak ada test yang memanggil upstream asli
atau membutuhkan key asli.** Fake upstream adalah axum router lokal yang
menjawab per rute. Perilaku yang diklaim dokumen ini tanpa test di sini
dianggap belum terbukti.

## Perintah standar

```powershell
cargo test --manifest-path gateway/Cargo.toml
cargo clippy --manifest-path gateway/Cargo.toml -- -D warnings
cargo fmt --manifest-path gateway/Cargo.toml -- --check
cargo build --release --manifest-path gateway/Cargo.toml
```

Gerbang sebelum change di-archive (dari tasks archive sebelumnya, tetap berlaku):

1. `cargo test` hijau penuh (unit + e2e).
2. `cargo clippy -- -D warnings` bersih.
3. `cargo fmt --check` bersih.
4. `cargo build --release` berhasil.

## Yang belum ada (gap terhadap brief §4)

| Gap | Rencana |
|---|---|
| CI (fmt/clippy/test) | ✅ `.github/workflows/ci.yml` — fmt, clippy `-D warnings`, test `--locked`, bench compile-check; job terpisah untuk supply-chain, Docker+smoke, dan gitleaks |
| `cargo audit` + `cargo deny` | ✅ Keduanya hijau lokal (audit: 0 kerentanan, 1 unmaintained warning `instant` transitif criterion; deny: lisensi/advisory/sources ok dengan `deny.toml` di root). Terverifikasi CLI lokal, workflow CI memanggil perintah yang sama |
| `#![forbid(unsafe_code)]` | ✅ Aktif di `gateway/src/lib.rs`; compiler menolak `unsafe` baru |
| Dockerfile multi-stage | ✅ `Dockerfile` di root (rust:1.98-slim build → debian-slim runtime, user non-root 10001, config via mount, secrets via env). Build image lokal bulan ini tidak terverifikasi karena Docker daemon mesin dev tidak berjalan — CI job `docker` memverifikasinya di runner |
| Golden-file translasi format | Belum relevan — tidak ada translasi format (ADR-0002). Wajib ada sebelum provider adapter pertama |
| Proptest/fuzz parser (SSE, TOML, JSON body) | Roadmap tahap 1 untuk parser SSE + config; fuzzing berkelanjutan setelahnya |
| Test disconnect klien membatalkan upstream | Wajib di tahap 1 bersama perbaikan cancel (08) |
| Test tool-call streaming (fragmen JSON) | Tambah fake-upstream asserting `tool_calls` fragmen utuh, tahap 1 |
| Benchmark criterion + load test (oha/k6) | Tahap 1; target overhead <1–5 ms p99 harus diukur, bukan diklaim |
| Contract test SDK resmi OpenAI/Anthropic (Python/JS) | Roadmap tahap 5 (setelah endpoint Anthropic ada) |

## Aturan kontribusi test

1. Fitur tanpa test = belum selesai. Setiap requirement baru di OpenSpec harus
   punya skenario yang ter-cover minimal satu test (unit atau e2e).
2. Test weighted-random memakai RNG ter-seed (`seeded_rng`) dan toleransi
   statistik — jangan menggantinya dengan `thread_rng` yang flaky.
3. `unwrap()`/`expect` bebas di kode produksi jalur request; di test boleh.
   Startup memakai error terstruktur (`Config::load`, `build_client`);
   jangan mengembalikan pola panic untuk kegagalan yang dapat dipulihkan
   atau dijelaskan sebagai kesalahan konfigurasi.
4. Test e2e berbagi port? Suite saat ini memakai router in-process tanpa bind
   port bersama; jangan menulis test yang butuh port tetap.
