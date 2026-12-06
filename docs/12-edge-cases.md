# 12 — Edge cases

Daftar ini menjawab §5 brief satu per satu terhadap implementasi saat ini.
Status: ✅ ditangani · ⚠️ sebagian/gap tercatat · ⛔ di luar scope (ADR).

| Edge case (brief) | Status gateway ini |
|---|---|
| Event SSE terpotong di batas chunk TCP | ✅ Parser stateful: sisa tanpa `\n` di-carry antar chunk (`rewrite_sse`, `proxy.rs`); flush paksa > 1 MiB tanpa newline agar memori terkendali. Test: malformed-chunk passthrough di e2e |
| Client disconnect harus membatalkan upstream | ⚠️ Drop body stream menghentikan penarikan chunk (reqwest membatalkan request yang di-drop), tetapi belum ada cancel deterministik via `tokio::select!` dan belum ada test disconnect. Perbaikan tahap 1 (08) |
| Usage tidak selalu muncul di stream | ❌ Gateway tidak meng-inject `include_usage` dan tidak menghitung fallback. Pencatatan usage = tahap 1 (ambil) + tahap 4 P1 (simpan/biaya). Fallback token counting lokal = P1 |
| Tool call stream datang bertahap (fragmen JSON) | ✅ Gateway tidak pernah mem-parse isi `delta`/`tool_calls`; fragmen diteruskan verbatim. Yang diutak-atik hanya field `model` per baris |
| Header hop-by-hop tidak diteruskan mentah | ✅ `preserve_headers` membuang `transfer-encoding`, `connection`, `content-length` (+ nilai kosong). Test unit filter ada |
| Jangan teruskan `Authorization` klien ke provider | ✅ Request upstream dibangun gateway sendiri dengan pool key; header klien tidak pernah diteruskan |
| Beda semantik antar provider (system role, `max_tokens` wajib Anthropic, urutan role, multimodal) | ⛔ Di luar scope — satu dialek OpenAI (ADR-0002). Translasi = tahap 5 roadmap |
| 429 provider vs 429 gateway dibedakan di log/metrik | ⚠️ Hari ini 429 yang sampai ke klien selalu berasal dari upstream (passthrough body asli) atau `429 rate limited` sintetik saat attempt habis; belum ada metrik/log terstruktur yang membedakannya. Pembeda penuh menyusul metrics (tahap 4) |
| Request besar (gambar base64) memakan memori | ⚠️ Batas 16 MiB (layer + cap baca). Body di-buffer penuh karena rewrite `messages` — streaming body request belum didukung. Batas efektif = min(config, konstanta) sampai disatukan (06) |
| Clock skew window rate limit terdistribusi; race budget | N/A hari ini (tidak ada rate limit terdistribusi/budget). Syarat desain saat masuk P1: operasi atomik (Lua di Redis) — sudah dicatat di 02 §1.7 |
| Prompt caching provider rusak bila gateway mengubah prefix | ✅ Diketahui & disengaja: injeksi operator di index 0 memang mengubah prefix untuk alias ter-flag (05). Untuk alias yang tidak ter-flag, gateway tidak menyentuh `messages` sehingga prefix klien utuh |
| Konsistensi cache hit vs miss (`id`, `created`, `usage`) | N/A — tidak ada cache. Berlaku sebagai syarat desain saat cache masuk (tahap 4): field itu harus dinormalisasi agar hit dan miss tak terbedakan |

## Edge case tambahan yang ditemukan di kode ini

| Kasus | Perilaku & di mana |
|---|---|
| `Retry-After` upstream | Diteruskan ke klien pada error terakhir; **tidak** dipakai untuk cooldown/retry (gap tahap 1) |
| Dua alias → upstream sama, satu ter-flag inject | Keduanya ter-inject (pencocokan per upstream model, 05) |
| Semua bobot key = 0 | `select` mengembalikan `None` → permukaan error seperti pool kosong (503 / error terakhir) |
| Reload config saat 429 cooldown berjalan | State cooldown/retire **reset total** oleh `rebuild` (07) — disengaja & ter-spec |
| Proxy upstream diubah saat hot reload | Tidak berlaku sampai restart (client dibangun sekali) — dinyatakan di 06 |
| Body respons non-streaming bukan JSON | Diteruskan apa adanya; rewrite `model` hanya bila parse berhasil |
| Chunk SSE berisi `data:` tanpa JSON valid | Diteruskan byte-for-byte (aturan keras 08 §2) |
| Upstream mengirim header kosong | Dibuang oleh `preserve_headers` (`v.to_str()` kosong) |
