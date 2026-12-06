# Design — Gatewhy Console

<!-- impeccable:design-schema 1 -->

Sistem visual permukaan utama konsol Gatewhy (`design/index.html`, halaman `/`).
Dunia: **Ikeda Datamatics** (data-sublime field) — dipilih user pada decision
round 2026-12-05 mengalahkan grounded roll "Jadwal Kereta Api — Papan Pool"
(seed:07dc88dee593aa57). Direction contract: `.impeccable/surfaces/index.md`.
Mode: **Operate** — operator menyelesaikan tugas memindai kesehatan; dunia hanya
menyumbang type, palette, density, dan satu signature move (field bar+sine).

## Warna (palette/material)

Hitam-putih murni. Tanpa abu sebagai warna permukaan, tanpa warna aksen.

| Token | Nilai | Pakai |
|---|---|---|
| `color/void` | `#000000` | Ground halaman, teks pada zona inversi |
| `color/lumin` | `#FFFFFF` | Teks utama, bar field, hairline penuh, zona inversi (baris Retire) |
| `color/ink-dim` | `#B8B8B8` | Teks sekunder di atas void |
| `color/ink-faint` | `#8C8C8C` | Label mikro, mask, caption |
| `color/hair` | `#E6E6E6` | Hairline utama 1px |
| hair-dim / hair-faint | `#737373` / `#2E2E2E` | Hairline sekunder/kerangka field |

State dibedakan **tanpa warna**: Aktif = teks + bar penuh; Cooldown =
outline putus-putus + hitungan detik tersisa; Retire = baris terinversi penuh
(putih) + teks alasan. Ini pengecualian sadar dari konsensi "state colours on
top of palette" — dunia Ikeda melarang warna, dan contract mencatatnya.

## Tipografi

Satu muka untuk segala hal: **IBM Plex Mono** (400/500/600), tabular figures
selalu aktif. Display 80px/600 untuk judul halaman; nama key 16px/600; status
13px/600 letterspaced; body/label 11–13px. Label caps memakai tracking
0.14–0.34em — temuan detector `wide-tracking`/`tiny-text` yang tersisa adalah
pola dunia ini (label pendek), bukan body text; floor fungsional 11px dijaga.

## Komposisi & signature move

Shell standar produk se-kategori (topbar brand+nav, strip status, heading +
panel data, tabel pool, panel log/model/gateway, footer) — navigasi dan kontrol
tidak pernah berbentuk kostum dunia. Signature move: **field bar+sine** di
panel "FIELD / TRAFIK 24 JAM" — 220 bar request-per-menit yang disusun dari
data deterministik (seed tetap) dengan kurva sine hairline melintasi field dan
satu penanda onset (kotak + label "ONSET 09:41 · 429") pada lonjakan 429.
Di HTML ia canvas teranimasi pelan; di FigCraft ia vektor (path bars + points
sine) yang bisa diedit. Menghormati `prefers-reduced-motion` (frame statis).

## Batas yang dinyatakan

- Semua angka (request, latency, token) adalah **data demo**. Backend belum
  menyediakan metrics/usage/Admin API (roadmap tahap 4) — footer halaman
  menyatakannya, dan tombol tulis ditandai "SEGERA". Halaman tidak mengklaim
  kemampuan yang belum ada.
- Field adalah representasi visual trafik, bukan grafik data nyata; sumbunya
  diberi label jujur (BAR = request per menit, SINE = baseline harian).
- Radius 0 di mana-mana; hairline 1px adalah satu-satunya "border".

## Verifikasi

- Screenshot 1440×900 + 390×844 via `impeccable shot` (`.impeccable/review/`).
- Detector Impeccable: 22 temuan tersisa, semua `tiny-text`/`wide-tracking`
  pada label mikro dunia Ikeda (sengaja, dicatat di atas).
- Kanvas FigCraft (link join user): dua belas page desain, masing-masing
  satu frame 1440×1424 berisi layer yang bisa diedit + shell standar
  bersama (topbar, nav dengan item aktif, strip status, footer demo):
  1. "Gatewhy — Papan Pool" (opening page, `/`) — 146 layer: field vektor,
     4 baris pool, panel Log/Model/Gateway.
  2. "Gatewhy — Pool" — tabel key lengkap (winbar, mask, status) + form
     tambah/edit key pratinjau (menunggu Admin API tahap 4).
  3. "Gatewhy — Model" — tabel 5 alias + tag INJEKSI + panel pratinjau
     injeksi prompt (insert di indeks 0, teks prompt tidak ditampilkan).
  4. "Gatewhy — Log" — filter chips, tabel kejadian, panel detail request
     pratinjau (menunggu tracing terstruktur tahap 1).
  5. "Gatewhy — Pengaturan" — form baca-saja dari config.toml saat ini
     (Server, Upstream, Routing & Retry, Health & Hot Reload).
  6. "Gatewhy — Providers" — pola skala besar: 12 pool provider dalam satu
     tabel (health agregat per pool, status SEBAGIAN COOLDOWN/RETIRE/
     BELUM TERDAFTAR) dengan pencarian lokal. Semua angka demo; backend
     saat ini satu upstream (Tahap 3 membuka deployment).
  7. "Gatewhy — Provider Detail" — satu pool dibuka: tabel key di dalam
     pool + tabel model di dalam pool + panel konsep Deployment.
  8. "Gatewhy — Deployments" — satu alias → banyak deployment (provider,
     base URL, bobot %, peran UTAMA/CADANGAN/FALLBACK) dengan fallback
     chain dan panel strategi seleksi Tahap 3.
  9. "Gatewhy — Profil & Alias" (Tahap 7a) — provider bersama + keys,
     rantai override, tabel alias/profil model, panel pemilihan key.
  10. "Gatewhy — Semantic Cache" (Tahap 7c) — pengaturan per alias,
      cara hit diputuskan, log keputusan terakhir.
  11. "Gatewhy — Realtime" (Tahap 7d) — sesi langsung, cara sesi dibuka,
      kontrak error endpoint.
  12. "Gatewhy — Share" (Tahap 7e) — daftar share aktif, form buat share
      pratinjau, pratinjau halaman baca /share/{id}.
  Verifikasi tiap page via export PNG `file.export` dan inspeksi visual
  (artefak `.impeccable/review/figcraft-*.png`, treadmill terakhir
  `figcraft-{profiles,semantic,realtime,share}.png` bersih tanpa
  tabrakan); semua tabrakan teks yang ditemukan render pertama pada
  page-page awal diperbaiki di kanvas (page awal tidak digambar ulang
  pada sesi Tahap 7 — ekspornya tetap artefak historis).
  Page 1 kosong; tidak ada layer design yang menggantung di luar frame.
  Script pembangunnya di `tools/figcraft/build-*.mjs` (helper bersama
  `build-lib.mjs`) — bisa dijalankan ulang untuk regenerasi.
  Catatan sesi 2026-12-06: `inspect_document` sesaat setelah join
  melaporkan hanya page aktif pertama (Page 1) sebelum document
  termuat penuh — empat page baru Tahap 7 terverifikasi berada
  sebagai page terpisah (satu frame 1440×1424 per page, 80–108
  layer), berdampingan dengan page 1–8 yang lama.
