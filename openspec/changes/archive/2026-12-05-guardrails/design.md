# Design — Guardrails Bertahap

## Context

Sumber alamat klien saat ini tidak terekam sama sekali: handler tidak
menerima `ConnectInfo`. Identitas sudah ada per request (route_request).

## Decisions

### 1. Alamat dari koneksi TCP, bukan header

`axum::serve` dengan `into_make_service_with_connect_info::<SocketAddr>()`
memberi `ConnectInfo<SocketAddr>` ke setiap request. Header
`X-Forwarded-For` sengaja **tidak** dipercaya: klien langsung dapat
memalsukannya, dan proxy tepercaya di depan gateway adalah keputusan
deployment yang dinyatakan (bind lokal + terminasi di LB) — bila satu
hari dipercaya, itu keputusan ADR baru.

Test in-process (oneshot) tidak memiliki ConnectInfo: extractor
opsional — absen berarti "tidak diketahui" dan, bila allowlist
disetel, **ditolak** (fail-closed untuk jalur yang tidak bisa
memverifikasi). E2E yang membutuhkan alamat memakai server TCP nyata
(pola spawn_router yang sudah ada).

### 2. CIDR matching ditulis tangan (IPv4 + IPv6)

Parser kecil: entri adalah IP tunggal atau `addr/prefix`. Validasi
saat load (parse gagal → config ditolak). Pencocokan pada u128 untuk
v6 dan u32 untuk v4; v4-mapped-v6 dinormalisasi ke v4.

### 3. Security headers di satu titik keluar

Ditambahkan di akhir `route_request` (setelah handler, sebelum
return) — mencakup error gateway, relay, dan passthrough yang
dibangun gateway. Header yang sudah disetel handler/upstream tidak
ditindih bila sudah ada (upstream menang untuk field yang sama).

### 4. Scrub helper sebagai satu pintu

`util::scrub_secrets(text)` mengganti pola token yang dikenali.
Dipakai pada: nama target audit (target berasal dari path admin —
nama bisa berisi apa saja), dan tersedia untuk record masa depan.
Bukan pengganti konstruksi ADR-0006 (secret tidak pernah masuk
struktur data) — ini lapis kedua untuk teks bebas.

## Risks / Trade-offs

- Di belakang proxy, alamat koneksi adalah alamat proxy, bukan klien
  akhir — allowlist menjadi allowlist proxy; dinyatakan di docs.
  Inilah mengapa header forwarded tidak dipakai secara diam-diam.

## Open Questions

Tidak ada.
