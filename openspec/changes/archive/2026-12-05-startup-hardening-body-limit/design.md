# Design — Startup Hardening & Body Limit Tunggal

## Context

Dua penegak batas body hari ini: `RequestBodyLimitLayer` di `build_router`
(dari `config.server.body_limit_mb` saat startup) dan
`axum::body::to_bytes(body, 16 * 1024 * 1024)` hardcode di
`ChatProxy::chat_completions`. Yang lebih kecil menang diam-diam.
`build_client` memakai dua `expect`. Belum ada `#![forbid(unsafe_code)]`.

## Goals / Non-Goals

**Goals:**
- Satu sumber kebenaran: `server.body_limit_mb` dari config aktif.
- Perubahan `body_limit_mb` berlaku saat hot reload (bonus dari membaca
  config aktif per request, bukan layer statis startup).
- Kegagalan startup (proxy URL invalid, client builder gagal) menjadi error
  terstruktur yang teruji, bukan panic.

**Non-Goals:**
- Rebuild reqwest client saat reload (proxy/timeout tetap startup-only).
- Mengubah semantik hot reload lain (swap tetap validate-before-swap).

## Decisions

### 1. Handler menjadi penegak tunggal; layer router dihapus

`chat_completions` membaca limit dari snapshot config aktif
(`cfg.server.body_limit_mb * 1024 * 1024`) dan meneruskannya ke
`to_bytes`. `build_router` kehilangan parameter `body_limit` dan layer
`RequestBodyLimitLayer`.

Alternatif yang ditolak:
- *Tetap dua lapis tapi disinkronkan dari satu konstanta/fungsi*: masih
  menyisakan layer statis yang tidak berubah saat reload — operator
  menaikkan limit via config lalu heran tidak berefek sampai restart.
- *Handler membaca limit dari state startup (field di `SharedState`)*:
  sama masalahnya; limit harus hidup dari config aktif seperti
  `max_retries` yang sudah dibaca per request.

Trade-off yang diterima: handler membaca body utuh ke memori sampai
batas limit (perilaku yang sama dengan sebelumnya — gateway memang harus
mem-parse JSON untuk rewrite `model`/injeksi), dan penolakan terjadi
setelah layer tidak ada. `to_bytes` tetap membatasi alokasi sampai limit.

### 2. `BuildClientError` dengan `thiserror`, `build_client -> Result`

Varian: `InvalidProxyUrl { url, source }` dan `BuildFailed(source:
reqwest::Error)`. `main` melakukan match dan exit 1 dengan pesan jelas.
Alternatif ditolak: mengembalikan `ConfigError` yang sama — kegagalan
build client bukan kesalahan file config semata (bisa dari TLS backend),
dan memisahkannya menjaga `config` tetap soal file.

### 3. Validasi `body_limit_mb >= 1`

Limit 0 berarti semua request ditolak 413 — hampir pasti kesalahan
operator. Menolaknya di `validate()` konsisten dengan penolakan secret
kosong (ADR-0006) dan memakai jalur reload-tolak yang sudah ada.

## Risks / Trade-offs

- **Perilaku berubah untuk config dengan limit > 16 MiB**: sebelumnya
  efektif 16 MiB diam-diam; sekarang nilai config yang berlaku. Ini
  perbaikan yang disengaja dan dicatat di docs/06.
- **Perilaku berubah untuk config dengan limit < 16 MiB**: sebelumnya
  layer router sudah menolak; kini handler yang menolak dengan 413 yang
  sama — permukaan klien tidak berubah.
- `tower-http` mungkin menjadi dependensi tak terpakai setelah layer
  dihapus; diperiksa saat implementasi (cargo clippy tidak mengeluh
  soal dependensi tak terpakai secara default; penghapusan menunggu
  change yang menyentuh `Cargo.toml` secara sadar).

## Migration / Rollback

- Deploy: binary baru membaca config yang sama; tidak ada migrasi config
  (kecuali config dengan `body_limit_mb = 0` akan ditolak — memang tidak
  valid). Rollback: kembali ke binary sebelumnya; file config tidak
  berubah formatnya.

## Open Questions

Tidak ada.
