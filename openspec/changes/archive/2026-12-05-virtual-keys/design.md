# Design — Virtual Key Per-Klien

## Context

`valid_auth` saat ini: hash token vs `gateway_key_hash()` constant-time.
`models_list` mengembalikan semua alias. Usage log tidak membawa klien.

## Goals / Non-Goals

**Goals:**
- Identitas per-klien yang dapat dibatasi modelnya dan kedaluwarsanya.
- Master key lama tetap berfungsi persis (identitas `master`).
- Seam bersih: sumber identitas adalah modul baru `auth.rs` yang
  membaca snapshot config; Admin API (4.5) dapat menggantinya dengan
  store tanpa menyentuh handler.

**Non-Goals:**
- DB/store dinamis, pembuatan key via API (4.5).
- RBAC/organisasi (4.9).

## Decisions

### 1. Dua bentuk kredensial per client key: `key_hash` atau `key_env`

Tepat satu wajib ada. `key_hash` = hex SHA-256(token). `key_env` =
referensi `env:VAR` yang diresolve saat load (ADR-0006) lalu di-hash
di memori; nilainya sendiri tidak disimpan. Keduanya tidak pernah
berisi plaintext di file.

### 2. `ClientIdentity` sebagai nilai yang dibawa handler

`{ name: String, allowed_models: Option<Vec<String>>, is_master: bool }`
None = tak teridentifikasi. Master selalu `allowed_models = None`
(= semua).

### 3. Allowlist ditegakkan setelah alias dikenal

Urutan per request chat/passthrough: auth → parse/validasi bentuk →
resolve alias (tak dikenal tetap 400) → cek allowlist (alias klien
di luar daftar → 403 `model_not_allowed`) → attempts. Untuk
moderations tanpa model: allowlist tidak berlaku (tidak ada model).

`GET /v1/models`: master semua alias; client key ter-filter daftarnya
(interseksi dengan alias terkonfigurasi).

### 4. Expiry sebagai unix detik opsional

`expires_at` (u64 unix seconds). Kedaluwarsa → tidak cocok (401,
sama seperti key salah) — tidak membocorkan keberadaan key kedaluwarsa.

### 5. Hash komparasi tetap constant-time per kandidat

Token di-hash sekali, dibandingkan constant-time terhadap master dan
setiap client key yang ada (daftar operator kecil; dipercepat dengan
pra-hash saat load disimpan di snapshot config `client_key_hashes`).

## Risks / Trade-offs

- Daftar client key besar memperlambat auth O(n) — diterima untuk
  skala operator kecil-menengah; indeks hash dapat ditambah kemudian
  tanpa mengubah kontrak.
- Config file sebagai store: rotasi butuh reload (sudah ada hot-reload).

## Open Questions

Tidak ada.
