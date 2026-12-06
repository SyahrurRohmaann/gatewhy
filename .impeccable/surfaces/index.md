# Surface: Halaman utama konsol Gatewhy (`index.html`)

- Mode: **Operate** — operator menyelesaikan tugas: memindai kesehatan gateway, pool key, dan alias dalam hitungan detik.
- Scope: satu halaman penuh (shell + area kerja), data demo berlabel synthetic. Backend nyata (Admin API/usage store) adalah roadmap tahap 4 — halaman ini tidak mengklaimnya sudah ada.

## Direction contract

THESIS: Papan pool sebagai *field* data hitam-putih — operator membaca kesehatan gateway seperti membaca sinyal: kepadatan baris, bukan kartu-kartu angka. Menolak dashboard SaaS generik (sidebar gelap + empat kartu stat + grafik garis ungu).

OWN-WORLD: Pure black #000000 / pure white #FFFFFF, tanpa abu dan tanpa warna (kecuali satu pengecualian operasional: status Retire memakai inversi penuh, bukan merah). Satu muka monospace tabular untuk segala hal (display, label, data) — dunia Ikeda memang satu suara. Bar-field barcode dari div 1-3px disusun dari data per-key; kurva sine hairline melintasi field; hairline 1px putih di atas hitam (dan sebaliknya di zona inversi) sebagai satu-satunya "border". Radius 0 di mana-mana.

STORY: Operator membuka halaman → baris status atas menjawab "gateway hidup?" (200 /healthz, jam UTC berjalan, jumlah key sehat) → matanya turun ke field pool: empat key sebagai empat jalur bar dengan status tertulis sebaris (AKTIF / COOLDOWN 42DTK / RETIRE 18:24) → satu key cooldown yang berubah baru saja ditandai onset → ia tahu dalam 3 detik: satu key retire (periksa, kemungkinan dicabut), satu cooldown 42 detik, dua aktif membawa trafik.

FIRST VIEWPORT: Header tipis (wordmark GATEWHY + nav FIELD/PETA/LOG/SYS dalam dunia ini menjadi RINGKASAN/POOL/MODEL/LOG/PENGATURAN standar, item aktif terinversi putih) → strip status mono (GATEWAY OK · 127.0.0.1:8080 · 2/3 KEY SEHAT · jam UTC) → judul besar mono "PAPAN POOL" → sebelah kanan judul, field bar+sine kecil per pool (canvas, data demo) → tabel pool empat baris: nama ter-mask, bobot, status+teks, bar mini jendela cooldown, model. Primary action: tidak ada hero CTA; aksi utama adalah membaca dan (nanti) membuka key ter-retire untuk diperiksa tombol "Periksa key" standar di barisnya.

FORM: Arah dunia baru (challenger katalog `ikeda-datamatics`) yang menang atas grounded roll #7 kandidat "Jadwal Kereta Api — Papan Pool" (seed:07dc88dee593aa57) setelah ditimbang user secara eksplisit di decision page. Donasi yang diangkat: presisi tabular ekstrem (Ikeda dinilai declined oleh saya, dipilih user — verdict dicatat, pilihan user menang). seed: none (pinned by user choice on decision page, ANSWER optionId challenger-ikeda, catalogId ikeda-datamatics)

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

## Keputusan turunan (dari contract, bukan nego ulang)

- Status colors: dunia Ikeda melarang warna; status dibedakan dengan inversi (Retire = baris terinversi penuh) + teks wajib. Cooldown = outline putus-putus + hitungan. Tidak ada merah/amber — craft-floor "state colours sit on top of palette" dikalahkan oleh pin dunia user, dicatat di sini.
- Motion: satu momen saja — field canvas berjalan pelan (sine + bar bergeser deterministik), berhenti total pada `prefers-reduced-motion`. Inversi hanya saat interaksi (hover baris/fokus), tidak pernah strobo otomatis.
- Semua angka demo diberi label synthetic di kaki halaman dan caption kecil di panel trafik; tidak ada klaim kemampuan backend yang belum ada (tombol aksi yang belum berfungsibackend diberi label "segera" atau non-aktif dengan alasan).
