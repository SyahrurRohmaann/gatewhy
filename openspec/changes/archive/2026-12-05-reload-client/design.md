# Design — Reload Memperbarui HTTP Client

## Context

`SharedState { config: Arc<AppConfig>, client: reqwest::Client }` — client
statis. `AppConfig::swap` me-rebuild pool lalu menukar `RwLock<Config>`.
Handler memakai `self.state.client.post(...)` langsung.

## Goals / Non-Goals

**Goals:**
- Perubahan `[upstream].proxy` dan timeout berlaku setelah reload,
  tanpa restart.
- Kegagalan rebuild tidak pernah menyisakan keadaan setengah-tertukar.

**Non-Goals:**
- Mengganggu attempt yang sedang berjalan (snapshot per attempt).

## Decisions

### 1. Client tinggal di `AppConfig` sebagai `RwLock<reqwest::Client>`

`SharedState` menyusut menjadi hanya `config: Arc<AppConfig>`; akses
client menjadi `state.config.client().await`. `AppConfig::new`
menerima `Config` dan membangun client awalnya di dalam (gagal →
error konstruksi yang ditangani pemanggil — `AppConfig::new` menjadi
`Result` atau pemanggil membangun client dan menyerahkannya; pilihan:
`AppConfig::new(cfg) -> Result<Arc<AppConfig>, BuildClientError>`
agar invariant "config dan client selalu sepasang" tak bisa dilanggar
oleh pemanggil yang lupa menyamakan).

Alternatif ditolak:
- *`RwLock<Client>` terpisah di `SharedState`*: dua tempat swap
  (config dan client) membuka jendela inkonsistensi antar-keduanya.
- *Watcher membangun client lalu memanggil setter*: sama.

### 2. `swap` membangun client baru sebelum menukar apa pun

Urutan baru `swap(new_cfg) -> Result<(), BuildClientError>`:
1. `build_client(&new_cfg)?` — gagal → kembalikan error, tidak ada
   yang berubah (config lama, pool lama, client lama utuh).
2. `pool.rebuild(&new_cfg)` (perilaku lama).
3. Tukar `RwLock<Config>` lalu `RwLock<Client>` (atau satu lock
   gabungan bila perlu atomisitas silang — lihat risiko).

Pemanggil di watcher sudah menangani `Err` reload dengan log
"keeping old config" — pesan error kini mencakup kegagalan client.

### 3. Snapshot per attempt di handler

`forward` membaca `let client = self.state.config.client().await.clone()`
di awal attempt (`reqwest::Client` murah di-clone, berisi Arc pool
koneksi). Attempt yang sedang berjalan tidak terpengaruh swap.

Risiko inkonsistensi antar-attempt dalam satu request (attempt 1
client lama, attempt 2 client baru setelah reload di tengah) diterima:
semantiknya sama dengan `max_retries` yang juga dibaca per request.

## Risks / Trade-offs

- **Dua lock terpisah** (`cfg` dan `client`) dapat terbaca sesaat tidak
  sepasang oleh handler yang membaca keduanya berurutan (mis. body
  dari config baru, client dari config lama). Diterima: pasangan
  tersebut tidak pernah bertentangan secara berbahaya — client hanya
  memengaruhi transportasi (proxy/timeout), bukan routing/semantik.
  Alternatif satu lock gabungan ditolak karena akan menahan lock cfg
  selama panggilan upstream (melanggar invariant ADR-0003).
- **Pool koneksi lama dibuang** saat rebuild: koneksi idle lama ditutup
  oleh drop client lama setelah attempt terakhir yang memakainya
  selesai. Diterima (reload adalah kejadian langka).

## Migration / Rollback

- Tidak ada perubahan format config. Rollback: binary sebelumnya
  mengabaikan client hasil swap seperti perilaku lama.

## Open Questions

Tidak ada.
