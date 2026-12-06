# Design — Otomasi: CI, Docker, Supply-Chain, Benchmark

## Context

Sembilan poin Tahap 1 lainnya sudah selesai; yang tersisa murni
infrastruktur kualitas. Tidak ada perubahan perilaku runtime yang
diperlukan — seluruh change ini adalah artefak di sekitar crate.

## Goals / Non-Goals

**Goals:**
- Setiap push/PR melewati gerbang yang sama dengan gerbang lokal
  (fmt/clippy/test --locked) tanpa bergantung ingatan manusia.
- Kerentanan dan pelanggaran lisensi tertangkap otomatis.
- Image container non-root yang dapat dijalankan dengan config mount
  read-only dan secret murni dari env.
- Baseline angka performa awal yang dapat dibandingkan antar-change.

**Non-Goals:**
- Publishing/rilis otomatis, multi-arch.
- Menjadikan angka benchmark sebagai gerbang CI numerik yang kaku.

## Decisions

### 1. Image glibc debian-slim, bukan distroless/musl

Binary Rust dengan rustls tidak butuh glibc secara fungsional, tetapi
debian-slim memberi CA certificates dan shell debugging dasar dengan
biaya kecil. Musl/distroless dicatat sebagai opsi bila kebutuhan
keamanan-minimal muncul. User dibatasi non-root uid 10001; binary
tidak menulis ke disk sehingga rootfs read-only aman.

### 2. Gerbang supply-chain dua lapis: audit + deny, deny sebagai kebijakan

`cargo audit` menjawab "ada kerentanan?"; `cargo deny` menjawab "apakah
pohon dependensi mematuhi kebijakan kita?". `deny.toml` mengunci:
advisories (yanked=deny, unmaintained/unsound=workspace),
licenses allow-list eksplisit (termasuk CDLA-Permissive-2.0 untuk CA
roots webpki dengan alasan tertulis), sources hanya crates.io.
Allow-list yang tak terpakai memunculkan warning untuk dibersihkan,
bukan kegagalan — disengaja agar tidak ada alasan mematikan gerbang.

### 3. Bench mengukur jalur nyata, bukan fungsi kosong

Criterion bench menjalankan request chat utuh melalui router asli ke
fake upstream lokal (loopback), termasuk auth, injeksi prompt, seleksi
pool, dan relay — angka yang regresi bila jalur request membengkak.
Di CI hanya compile-check: angka bench di runner bersama tidak stabil
untuk dijadikan gerbang.

### 4. Smoke memakai artefak yang sama dengan produksi

Script smoke menjalankan image Docker bila diminta (`--image`) atau
binary lokal (`--binary`), dengan fake upstream berbasis HTTP Python
di proses yang sama — memverifikasi permukaan yang dilihat operator:
health tanpa auth, models dengan auth, satu chat, lalu beban kecil
terukur. Stdout proses gateway dibuang ke DEVNULL dengan sengaja:
membiarkan pipe tanpa pembaca memblokir proses saat log memenuhi
buffer (ditemukan dan diperbaiki saat pengembangan script ini).

## Risks / Trade-offs

- **Docker tidak terverifikasi lokal** bila daemon tidak berjalan di
  mesin dev: Dockerfile tetap ditulis mengikuti pola standar dan job
  CI memverifikasinya; keterbatasan ini dinyatakan eksplisit di
  docs/10, bukan disembunyikan.
- **Gitleaks di CI** dapat memberi false-positive pada data dummy
  masa depan: dikelola lewat allowlist gitleaks repo bila muncul.

## Migration / Rollback

- Tidak ada migrasi runtime. Rollback: hapus artefak baru; binary
  gateway tidak berubah perilakunya.

## Open Questions

Tidak ada.
