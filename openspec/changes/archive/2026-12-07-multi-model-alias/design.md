# Design — Multi-model alias

## Context

`deployments_for` sudah menghasilkan daftar deployment ter-resolve
per alias, dan `run_attempts` sudah menangani daftar dari
provider/dialek mana pun (adapter per deployment, fallback
lintas deployment). Yang kurang murni deklaratif: cara menulis
“alias ini = profil A + profil B” tanpa menduplikasi entri
deployment per alias.

## Decisions

### 1. `model_profiles` pada AliasProfile

```toml
[models.alias_profiles.fast]
model_profiles = ["gpt-x", "claude-y"]   # urutan = urutan fallback awal
```

Resolusi: untuk tiap nama profil, satu `Deployment` sintetis
`{ name: <profil>, model_profile: <profil> }` di-resolve melalui
`resolve_deployment` yang sudah ada (dengan alias_profile yang
sama sebagai sumber override). Urutan daftar menjadi urutan
daftar deployment — strategi `priority` berarti urutan persis
ini; strategi lain tetap memakai urutan ini sebagai tie-break
daftar.

### 2. Konflik `model_profile` vs `model_profiles`

Keduanya disetel dalam satu AliasProfile → config ditolak saat
load. Alasan: deklarasi ambigu (tidak jelas mana yang menang);
operator harus memilih satu bentuk.

### 3. Validasi daftar

- Kosong bila disetel → tolak.
- Nama kosong/duplikat dalam daftar → tolak.
- Profil tak dikenal di mana pun dalam daftar → tolak
  (pesan menyebut profilnya).

### 4. Halaman Model menampilkan komposisi

`/model` saat ini membaca `/v1/models` + agregat `/metrics`
per upstream_model. Komposisi alias multi-model **tidak**
diekspos oleh endpoint yang ada — halaman menampilkan, per
alias, daftar upstream model yang benar-benar melayani alias
itu menurut `/metrics` (agregat `gatewhy_requests_total`
per alias × upstream_model sudah memisahkannya). Alias yang
belum pernah melayani request tampil dengan upstream-nya
kosong (jujur: belum ada sampel). Tidak ada endpoint baru.

## Risks / Trade-offs

- Alias multi-dialek berarti satu nama publik menyembunyikan
  perbedaan kapabilitas (mis. satu deployment mendukung tools,
  lainnya menolak `unsupported_content`). Itu perilaku yang
  sudah ada untuk deployment campuran sejak 7a; dinyatakan di
  docs, dan urutan daftar/strategi adalah kendali operatornya.
- Nama deployment sintetis = nama profil mengikat nama itu di
  metrics/log; mengganti nama profil mengganti labelnya
  (dinyatakan).
