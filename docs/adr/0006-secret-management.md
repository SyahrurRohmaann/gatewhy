# ADR-0006 — Manajemen secret: referensi env, tipe `SecretString`, constant-time auth

- Status: Accepted
- Konteks: Secret (gateway key, pool key upstream, password proxy) hari ini
  tertulis plaintext di `config.toml` yang di-hot-reload dari disk, disimpan
  sebagai `String` biasa (termasuk di `Debug` yang ter-derive), dan gateway
  key dibandingkan dengan `==` literal. Aturan "plaintext tidak pernah masuk
  log" saat ini dijaga disiplin, bukan struktur. Keputusan ini juga prasyarat
  konseptual Tahap 4 (virtual key + Admin API), di mana secret mulai disimpan
  dinamis di luar file config.

## Klasifikasi data (tiga kelas, perlakuan berbeda)

| Kelas | Contoh | Boleh keluar ke | Boleh ke log |
|---|---|---|---|
| **A — Tidak pernah keluar** | Pool key upstream, gateway key, proxy password | Hanya header `Authorization` ke upstream (pool key) / dibaca untuk verifikasi (gateway key) | ❌ (hanya nama key + hash boleh) |
| **B — Keluar sekali, disengaja** | System prompt operator (`[prompt]`) | Body request ke upstream sebagai pesan system indeks 0 | ❌ (isinya bisa berisi data pribadi) |
| **C — Boleh di-log** | Nama key, `key_hash`, status, alias, model | — | ✅ |

Prompt injeksi (kelas B) bukan secret-keamanan: ia meninggalkan proses ke
upstream by design. Ia tetap tidak boleh masuk log/`Debug` karena isinya
adalah teks bebas yang bisa memuat data pribadi.

## Keputusan

1. **Referensi env `env:VAR` di config.** Nilai-nilai kelas A (dan Bila
   diinginkan, kelas B) boleh ditulis sebagai `env:NAMA_VAR` di
   `config.toml`. `Config::load` men-resolve referensi terhadap environment
   proses; variabel yang tidak ada/kosong membuat load **ditolak** dengan
   pesan yang menyebut *nama* variabel, bukan nilainya — konsisten dengan
   pola validate-before-swap (ADR-0004): reload ditolak, versi lama tetap
   melayani. Nilai plaintext langsung tetap didukung (back-compat), tetapi
   pola yang direkomendasikan produksi adalah `env:`. Environment proses
   tidak berubah saat reload: rotasi lewat env butuh restart proses atau
   re-inject env oleh supervisor/container; rotasi lewat file tetap mungkin
   untuk nilai plaintext.
2. **Tipe `SecretString` untuk semua secret kelas A dan B di memori.**
   Newtype atas `String` dengan `Debug` yang mencetak `[REDACTED]`, akses
   plaintext hanya melalui `.expose()` (dipakai sesaat untuk membangun
   header `Authorization` / menyisipkan prompt), dan `Drop` yang
   menimpa buffer (`zeroize` manual tanpa dependensi baru). Berlaku untuk:
   gateway key (`AuthConfig`), pool key (`KeyEntry`/`KeyState`), password
   proxy (`ProxyConfig`), dan system prompt (`PromptConfig`). Konsekuensi:
   `{:?}` atas `Config`/`KeyState` mencetak `gateway_key: [REDACTED]` —
   struktur, bukan disiplin, yang menjaga janji "tidak masuk log".
3. **Constant-time auth.** `valid_auth` membandingkan hash SHA-256 dari
   token yang diberikan dengan hash gateway key yang tersimpan, memakai
   perbandingan constant-time atas 32 byte hash (`subtle`-equivalent yang
   diimplementasikan lokal untuk menghindari dependensi baru; urutan
   evaluasi tidak bocor melalui panjang atau prefix). Hash gateway key
   dihitung sekali saat config dimuat, bukan per request dari plaintext.
4. **`validate()` menolak secret kosong.** Selain gateway key (sudah ada),
   entri pool key dengan nilai kosong/dan nama kosong ditolak; nama pool
   key harus non-kosong dan unik (identitas operasional di log/UI).
   Ini menutup lubang: key kosong sebelumnya lolos validasi dan semua key
   kosong berbagi satu hash.

## Konsekuensi

- `config.toml` produksi direkomendasikan hanya berisi referensi
  `env:UPSTREAM_KEY_1`, `env:GATEWAY_KEY`, dst. File yang pernah memuat
  plaintext tetap harus dianggap terkontaminasi (rotasi bila pernah
  ter-commit/dibagikan).
- `.gitignore` mencakup `.env`, `config.toml`, `*.local.toml`;
  `.env.example` (tanpa nilai asli) menjadi dokumen variabel yang wajib
  disediakan operator. File `.env` **tidak** dimuat otomatis oleh binary
  (tidak ada `dotenvy`); supervisor/container yang meng-inject env.
- `Debug` yang ter-rekasi untuk kelas A/B membuat `tracing` aman secara
  konstruksi terhadap `{:?}` config/key-state. Test wajib membuktikan
  `{:?}` tidak memuat plaintext.
- Biaya: semua titik akses secret berubah ke `.expose()`; clone config
  menyalin buffer secret (sudah terjadi dengan `String` hari ini).
  Zeroize-on-drop bersifat best-effort (compiler dapat mengoptimalkan
  salinan), tetapi tetap mengurangi residu memori dibanding `String` biasa.
- Di luar cakupan ADR ini: enkripsi at-rest / secret manager (HashiCorp
  Vault, KMS) dan penyimpanan virtual key ter-hash — keduanya milik
  Tahap 4, di mana keputusan penyimpanan dinamis diambil.
