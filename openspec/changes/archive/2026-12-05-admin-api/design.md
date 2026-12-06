# Design — Admin API

## Context

`AppConfig::swap` sudah menjadi satu pintu mutasi yang tervalidasi
(config+pool+client atomik). Admin API tidak mengarang jalur kedua:
setiap mutasi adalah clone snapshot aktif → ubah → validate → swap.

## Decisions

### 1. Proteksi: identitas master saja

`authenticate` yang ada menghasilkan identitas `master` hanya untuk
gateway key. Endpoint admin menolak non-master (403) dan tak dikenal
(401). Tidak ada kredensial admin kedua di change ini.

### 2. Pembuatan key: token sekali tampil

POST menerima `{name, allowed_models?, expires_in_days?, budget_usd_micro?, rate_limit?}`
dan opsional `token` dari pemanggil; bila absen, gateway me-generate
`sk-gw-<32hex>`. Yang disimpan hanya SHA-256 hex-nya. Respons 201
memuat `token_once` — satu-satunya tempat plaintext muncul, sesuai
pola virtual key yang disengaja. Nama duplikat → 409.

### 3. Audit ring in-memory

`VecDeque<AuditEntry>` maks 256 di state admin (module-level di
AppConfig? lebih tepat di SharedState terpisah — disimpan di
`AdminState` di dalam `admin.rs` yang dipegang router via state
tambahan `Arc<AdminState>` di `SharedState`). Setiap mutasi sukses
mencatat; kegagalan tidak dicatat sebagai aksi (dicatat sebagai
`rejected` hanya bila terautentikasi master — agar percobaan tolak
terlihat; dinyatakan).

Penempatan: `SharedState.admin: Arc<AdminState>` agar `build_router`
dan `route_request` berbagi ring yang sama.

### 4. OpenAPI sebagai JSON statis dari tabel route

Dokumen OpenAPI 3.1 dibangun dari konstanta di `admin.rs` (bukan
crate utcodegen baru) — permukaan admin kecil dan stabil, cukup tabel
tangan yang teruji bentuk dasarnya (paths ada, security scheme ada).

### 5. Mutasi tidak menulis file

Perubahan hidup di memori sampai proses restart/reload dari disk —
dinyatakan di respons (`applied: "memory-only"`) dan docs. Ini
menghindari API menulis file yang juga di-watch (loop reload).

## Risks / Trade-offs

- Dua sumber kebenaran sesaat (disk vs memori) setelah mutasi admin:
  reload file berikutnya menimpa mutasi API. Dinyatakan; operator
  yang memakai API harus menyinkronkan file.
- Token sekali tampil hilang bila respons terpotong: operator membuat
  ulang key (DELETE+POST) — diterima.
