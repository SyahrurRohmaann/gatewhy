# 07 — Routing, key pool, dan resiliensi

Spec formal: `openspec/specs/key-pool/spec.md` +
bagian `proxy-routing` soal error terakhir. Dokumen ini menjelaskan *mekanisme*
dan *batasan ihwalnya*.

## Seleksi key

`PoolState::select` (`pool.rs`):

1. Snapshot semua key yang `available(now)`:
   `next_allowed_at <= now && retired_until <= now`.
2. Weighted-random: undi `0..total_weight`, jalan kumulatif, pemenang =
   snapshot terpilih (owned clone). RNG per-request di-seed dari waktu nanos
   (`ChatProxy::new`) — bukan `thread_rng`, supaya seleksi tidak pernah berbagi
   state RNG lintas task.
3. Key **tidak dikeluarkan** dari map selama panggilan upstream (desain lama
   "pop put-aside" sudah digantikan snapshot + `report`). Tidak ada lock yang
   dipegang lintas `.await`; dua request paralel boleh memilih key yang sama —
   itu disengaja, pool adalah rotasi probabilistik, bukan semaphore.

State per key: `name, key, weight, next_allowed_at, backoff_level, retired_until`.
Kunci map = `SHA-256(key)[..16 hex]` (`util.rs`) — plaintext tidak pernah
menjadi identitas di struktur data.

## Klasifikasi hasil & konsekuensi

Setiap attempt menghasilkan tepat satu `Outcome` untuk `pool.report`:

| Hasil upstream | Outcome | Efek ke key | Berikutnya |
|---|---|---|---|
| 2xx | `Success` | `next_allowed_at = now`, `backoff_level = 0`, `retired_until = None` | Return ke klien |
| 429 | `RateLimited { retry_after }` | Cooldown = `min(max(tangga 60→120→240→300s, Retry-After terparse), max_cooldown_secs)` (per kemunculan, cap level 3), `backoff_level++` | Rotasi: attempt berikutnya memilih key lain; body error disimpan sebagai error-terakhir |
| 401 / 402 / 403 | `AuthFailed` | `retired_until = now + 30 menit` | Rotasi seperti 429 |
| 400 / 404 / 422 | `Success` *(key tidak dihukum)* | Reset backoff key | **Fail-fast**: body upstream langsung ke klien, tanpa attempt lain. Request-nya yang salah, bukan key-nya |
| 5xx lain, error transport/timeout | *(tidak di-report)* | Key tidak berubah | Retry attempt berikutnya, key boleh sama |

Detail yang mudah salah baca:

- Cooldown dihitung dari `backoff_level` **saat report tiba**, lalu level
  naik. Tangga: 60, 120, 240, 300, 300, … Bila respons 429 membawa
  `Retry-After` delta-detik, durasi cooldown menjadi
  `max(tangga, hint)` yang dijepit langit-langit
  `[upstream].max_cooldown_secs` (default 1800). Format HTTP-date dan nilai
  tidak terparse diperlakukan sebagai "tidak ada hint". Level reset ke 0
  hanya oleh `Success` atau reload/probe.
- Antar-attempt ada jeda backoff eksponensial + jitter penuh:
  tidur uniform `[0, min(retry_backoff_max_ms, base_ms × 2^(attempts-1))]`
  sebelum attempt berikutnya — tidak pernah setelah attempt terakhir,
  sukses, atau fail-fast. Kunci: `[upstream].retry_backoff_base_ms`
  (default 100) dan `retry_backoff_max_ms` (default 2000).
- `probe()` (ticker `[health].probe_interval_secs`): key restricted yang
  jendelanya sudah lewat di-reset (`next_allowed_at = now`, retire dibersihkan,
  level 0). Probe **tidak** memanggil upstream — murni penjadwalan lokal.
  Key yang benar-benar sudah dicabut upstream akan gagal lagi pada request
  berikutnya lalu retire ulang; itu diterima (lihat ADR di proposal awal).

## Loop attempt & permukaan error

Total attempt = `1 + upstream.max_retries` (default 2 → maks 3 panggilan
upstream per request klien). Setiap respons error upstream yang *retryable/
rotatable* disimpan sebagai `last_fail` (status + body + header terfilter).

Saat `select` kehabisan key:

1. Bila `last_fail` ada → kembalikan **itu** (status & body asli upstream,
   mis. 429 `model_concurrency`), bukan 503 sintetik.
2. Bila tidak ada tetapi request ini pernah melihat auth-fail →
   `401 all keys failed auth`.
3. Selain itu → `503 no healthy key available`.

Saat attempt habis pada 429/auth/5xx, `last_fail` juga yang dikembalikan
(fallback body sintetik hanya bila `last_fail` entah bagaimana kosong).

## Yang belum ada (gap terhadap brief §1.6 — kerjakan berurutan)

1. ✅ **Backoff + jitter antar-attempt** — selesai (change
   `retry-after-backoff`): jeda eksponensial+jitter penuh dari config,
   hanya sebelum attempt berikutnya.
2. ✅ **`Retry-After`** — selesai (change yang sama): cooldown 429 =
   `max(tangga, hint delta-detik)` dijepit `max_cooldown_secs`.
3. **Timeout per model ❌**, TTFT timeout ❌, idle-stream timeout ❌. Saat ini
   satu timeout total reqwest untuk semua attempt.
4. **Circuit breaker per deployment ❌** — tidak ada entitas deployment hari
   ini. Cooldown per-key adalah satu-satunya proteksi.
5. **Fallback antar-model ❌** — satu alias = satu upstream model. Fallback
   chain butuh model group (roadmap tahap 3).

Jangan "memperbaiki" nomor 3 dengan menebak nilai di kode: butuh
kunci config baru + validasi + test, masuk lewat OpenSpec change.

## Semantik reload terhadap state pool

`AppConfig::swap` memanggil `pool.rebuild(new_cfg)`: map dibersihkan penuh,
state cooldown/retire/backoff semua key **reset**. Artinya key yang baru saja
di-retire karena 401 hidup lagi setelah reload berikutnya. Ini perilaku
ter-spec (`Runtime state reset on reload`) dan diterima: request pertama
setelah reload akan retire ulang dalam satu attempt bila key memang mati.
Jangan mengubahnya tanpa memahami spec itu.

## Invariant

- Klasifikasi status ↔ outcome di tabel atas tidak berubah tanpa spec change.
- 400/404/422 **tidak pernah** me-rotate atau me-retry. (404 dari gateway
  sendiri untuk path tak dikenal adalah hal lain — tidak menyentuh pool.)
- Sekali respons 2xx streaming mulai di-relay, tidak ada retry apa pun.
