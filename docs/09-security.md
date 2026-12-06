# 09 — Keamanan

Dokumen ini adalah aturan main keamanan gateway **hari ini**, bukan daftar
keinginan. Yang belum ada dinyatakan sebagai gap, bukan disembunyikan.

## Model ancaman (yang relevan untuk gateway ini)

1. Klien tanpa token enumerasi endpoint/model (mitigasi: semua endpoint
   non-health butuh gateway key, termasuk `/v1/models`).
2. Kebocoran pool key lewat log, error, metrik, atau repo (mitigasi: aturan
   di bawah; belum ada metrik/label).
3. Key upstream dicabut/dibatasi diam-diam → gateway terus menembak key mati
   (mitigasi: retire 30 menit + permukaan error asli; probe tidak memvalidasi
   key ke upstream).
4. Client disconnect tidak membatalkan upstream → token terbuang (gap §08).
5. Body raksasa (gambar base64) menghabiskan memori (mitigasi: batas 16 MiB
   dua lapis; streaming body request saat ini **tidak** didukung karena perlu
   rewrite `messages`).
6. Config rusak saat reload menjatuhkan layanan (mitigasi: validasi-sebelum-swap).
7. SSRF lewat base_url/proxy dari config — config adalah milik operator
   terpercaya; bukan permukaan klien. Klien tidak bisa menyetel upstream.

## Aturan keras (hard rules)

1. **Plaintext pool key tidak pernah** muncul di: `tracing::*!`, `println!`,
   body error, header respons, nama file, atau git. Satu-satunya tempat ia
   boleh hidup: `KeyState.key` di memori dan header `Authorization` ke upstream.
2. **Gateway key tidak pernah diteruskan ke upstream**, dan pool key tidak
   pernah dikembalikan ke klien. Header klien selain isi `messages` juga tidak
   diteruskan (gateway membangun request upstream sendiri) — jadi header
   internal klien tidak bocor secara bawaan.
3. **Hash untuk identitas, bukan untuk penyimpanan**: `key_hash` =
   SHA-256(key)[..16]. Ia adalah kunci map pool, bukan pengganti enkripsi.
4. **`config.toml` plaintext tidak di-commit.** `config.example.toml` dan
   `.env.example` hanya placeholder. Pola produksi mengikuti ADR-0006:
   config berisi `env:NAMA_VAR`, nilai di-inject supervisor/container, dan
   binary tidak memuat `.env` otomatis. Plaintext lokal tetap didukung,
   tetapi file yang pernah memuat secret dan pernah dibagikan/ter-commit
   harus diperlakukan terkontaminasi dan secretnya dirotasi.
5. Error ke klien tidak boleh menamai key/pool internal. Pesan yang ada hari
   ini (`invalid gateway key`, `no healthy key available`, dst.) aman;
   pesan upstream diteruskan apa adanya — sadari itu berarti body error
   upstream (yang bisa menyebut kuota/akun upstream) sampai ke klien.
   Itu keputusan sadar demi transparansi error (lihat change
   `proxy-error-transparency`), dan harus ditinjau ulang bila gateway
   terekspos ke klien yang tidak tepercaya.
6. TLS upstream via rustls; tidak ada fallback plaintext untuk `https://`.
   Listener plaintext hanya aman bila bind `127.0.0.1` di belakang
   reverse-proxy/LB yang menterminasi TLS. Jangan expose port gateway langsung
   ke internet dengan asumsi saat ini.

## Status kontrol (jujur)

| Kontrol | Status |
|---|---|
| Auth klien (1 gateway key bersama) | ⚠️ Master key tetap ada (SHA-256 constant-time, ADR-0006); kini berdampingan dengan virtual key per-klien (4.1) |
| Virtual key ter-hash (SHA-256) + tampil sekali | ✅ `[[auth.client_keys]]` hash-only / `env:` + expiry + allowlist model; token tampil sekali saat dibuat via Admin API; Admin API master-only (4.5) |
| Enkripsi key at-rest / secret manager (Vault/KMS) | ⚠️ Referensi `env:VAR` dan `SecretString` sudah ada (ADR-0006); enkripsi at-rest/secret manager masih ❌ (belum ada store persisten) |
| Secret scrubbing di log | ✅ Konstruksi (`Debug` teredaksi) + helper terpusat `util::scrub_secrets` untuk teks bebas pada record (guardrails) |
| Privacy mode (tidak simpan prompt/respons) | ✅ secara konstruksi (gateway tidak menyimpan request/response; usage store hanya agregat angka) |
| RBAC, Admin API, audit log | ⚠️ Admin API + audit ring master-only ✅; RBAC multi-peran ❌ (poin 9: hierarki org/team/user terakhir) |
| IP allowlist per key, CORS terkonfigurasi | ⚠️ IP allowlist ✅ per client key dari alamat koneksi TCP asli (bukan header forwarded); CORS tetap default sama-origin (klien JSON server-side) |
| Redaksi PII / prompt-injection detection / moderation konten | ❌ Dinyatakan: butuh model/daftar aturan eksternal — tidak dikerjakan dengan regex pura-pura (guardrails change mencatat batas ini) |
| SSRF untuk gambar via URL | N/A — gateway tidak me-fetch URL apa pun dari request klien (URL diteruskan ke upstream) |
| Security headers respons | ✅ `nosniff`/`no-store`/`no-referrer` pada semua respons route utama |
| `cargo audit` / `cargo deny` / `#![forbid(unsafe_code)]` | ✅ Ketiganya aktif: `forbid` di `lib.rs`; audit/deny terverifikasi lokal dan dijadwalkan di CI (`.github/workflows/ci.yml`); secret-scan gitleaks di CI |
| Batas body request | ✅ Tunggal dari `server.body_limit_mb` config aktif, termasuk setelah hot reload; `0` ditolak validasi (lihat [06](06-config.md)) |
| Login konsol (sesi cookie) | ✅ Halaman konsol (`/`, `/pool`, …) di balik sesi server-side 24 jam: cookie `gw_session` HttpOnly berisi id sesi acak (bukan token gateway), login memakai kredensial yang sama (`authenticate` + expiry), gagal dijawab generik 401. Sesi **tidak** diterima sebagai kredensial API mana pun; aksi tulis Admin dari browser tetap memakai header Authorization dari input per tab. `GET /share/{id}` sebaliknya **publik tanpa auth** (keputusan operator): snapshot bebas-secret, id-nya adalah capability-nya; pembuatan/pencabutan tetap Admin-only |

## Sebelum mengekspos gateway ke jaringan yang lebih luas

Syarat minimal (masuk roadmap tahap 1, dan diekspos hanya setelahnya;
poin 1–3 selesai, poin 4 sebagian):

1. ✅ Constant-time compare untuk gateway key.
2. ✅ Referensi secret via env dan `SecretString` untuk secret di memori.
3. ✅ Body limit tunggal dari config aktif (konstanta hardcode dihapus).
4. `cargo audit` + `cargo deny` di CI; `#![forbid(unsafe_code)]` sudah aktif.
5. Tinjau ulang passthrough body error upstream (aturan 5 di atas).
