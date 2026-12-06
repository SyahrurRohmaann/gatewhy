# ADR-0004 — Hot reload: validasi sebelum swap

- Status: Accepted
- Konteks: Operator perlu mengganti key/alias/prompt tanpa restart dan tanpa
  downtime. File config bisa saja tersimpan setengah jadi atau rusak saat
  diedit.

## Keputusan

Watcher (`notify`) memuat ulang file pada event `Modify`/`Create`. Config
baru hanya aktif setelah `load` + `validate` lolos; bila gagal, config lama
tetap melayani dan error di-log. Setelah swap berhasil, pool di-rebuild dari
config baru — yang me-reset state cooldown/retire/backoff semua key (ter-spec
di `openspec/specs/config`).

## Konsekuensi

- Swap bersifat atomik dari sudut handler (`RwLock<Config>` + rebuild pool).
- Batasan yang harus dinyatakan: `reqwest::Client` (proxy + timeout), body
  limit layer, interval health probe, dan bind host/port dibangun sekali saat
  startup dan **tidak** berubah saat reload (docs/06-config.md).
- Key yang di-retire karena 401 dapat hidup lagi setelah reload — diterima;
  request berikutnya akan retire ulang dalam satu attempt bila key memang mati.
