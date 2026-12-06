# Design — Fondasi Tenancy & Peran

## Context

Identitas per-request sudah ada (`ClientIdentity`). Admin API saat ini
master-only mutlak. Hierarki penuh (entitas org/team dengan lifecycle)
belum dibutuhkan — yang dibutuhkan adalah label kepemilikan yang
dapat ditegakkan dan dicatat.

## Decisions

### 1. Label opsional pada key, bukan entitas baru

`org`/`team` adalah string opsional pada `ClientKeyEntry`; identitas
membawanya. Tidak ada tabel org — agregasi usage per org/team cukup
dengan pengelompokan atas field yang ada (store sudah per identitas).

### 2. Peran tiga tingkat pada `ClientIdentity.role`

`Master` (dari gateway key) ⊃ `Admin` ⊃ `Member` ⊃ `Viewer`.
Default key tanpa role = `Member`. Nilai tak dikenal ditolak validasi.

### 3. Penegakan di gerbang admin (satu titik)

`require_master` saat ini digeneralisasi:
- `require_admin_write`: master atau role Admin;
- `require_admin_read`: master/Admin/Member;
- `require_usage_read`: + Viewer (hanya usage & pricing GET).
Endpoint dipetakan sesuai tabel di proposal. Audit actor memakai
nama identitas (bukan selalu "master").

Catatan cakupan: pembatasan "hanya org sendiri" untuk admin non-master
**tidak** ditegakkan di change ini (role admin = operator penuh di
instans ini) — dinyatakan eksplisit agar tidak memberi kesan isolasi
yang tidak ada. Isolasi per-org adalah pekerjaan lanjutan bila
dibutuhkan, di atas label yang sama.

### 4. SSO dinyatakan belum

OIDC membutuhkan pilihan IdP + discovery/jwks — keputusan deployment
operator. Titik integrasinya adalah `authenticate` (sumber identitas
dapat menghasilkan `ClientIdentity` yang sama dari token IdP kelak).

## Risks / Trade-offs

- Role admin non-master yang lolos menjadi hampir setara master untuk
  mutasi — dinyatakan di docs/09 agar operator tidak mengira ada isolasi.
