# Design — Policy Per-Model Per-Apikey

## Context

`run_attempts` berjalan per deployment dengan `max_attempts` global
(`1 + max_retries`). `PoolState::select_in` memilih key available
tanpa konsep in-flight. Semua knob baru bersifat opsional.

## Decisions

### 1. Steps per deployment di `RunAttempts`

`ResolvedDeployment.max_attempts: Option<u32>`; loop dalam deployment
memakai `dep.max_attempts.unwrap_or(global_total)`. Counter attempts
global untuk backoff tetap naik lintas deployment seperti sebelumnya.

### 2. Semaphore sebagai bagian snapshot `SelectedKey`

`PoolState` memegang `DashMap<String, Arc<Semaphore>>` per deployment
dan per `(deployment,key)`, dibuat saat rebuild dari config
(`max_concurrency` > 0). `select_in`:
- saring deployment-key yang semaphore-nya `try_acquire` berhasil —
  permit disimpan di `SelectedKey` sebagai `Option<OwnedSemaphorePermit>`
  (deployment) + per-key permit; drop snapshot / report melepaskan
  (permit drop otomatis). Report tidak perlu melepas eksplisit karena
  permit hidup di snapshot pemanggil sampai attempt selesai di kode
  pemanggil — tepatnya sampai `sel` keluar scope setelah outcome
  diproses, dan untuk streaming permit deployment/key tetap dipegang
  relay? Tidak: permit dipegang `SelectedKey` yang dikonsumsi
  `forward`; untuk streaming, `forward` mengembalikan Response dan
  `sel` drop di akhir `forward` — permit terlepas saat respons
  streaming sebenarnya masih mengalir. Diterima dan dinyatakan:
  concurrency membatasi **permulaan** attempt (setup), bukan durasi
  stream — yang berdurasi stream dibatasi timeout/heartbeat yang ada.
  Ini batasan sadar ADR-0008 poin 2 (in-flight = attempt aktif di
  gateway, bukan byte yang mengalir).

Sederhananya: permit dipegang selama pemanggilan `forward` setup +
pembacaan header (sampai outcome diketahui) untuk non-stream; untuk
stream, semaphore deployment terlepas setelah header diterima.
Dinyatakan di docs.

### 3. Context estimate di handler, sebelum attempts

Pemanggil masing-masing endpoint (chat/embeddings/completions/
responses/moderations) tidak perlu berubah: estimasi diterapkan di
`run_attempts` pada body per-deployment yang sudah dibangun —
`est_tokens = ceil(chars/4)`; bila deployment pertama yang eligible
melewati batasnya, request ditolak 413 segera (bukan fallback ke
deployment lain — batas adalah kebijakan operator untuk alias itu,
bukan kegagalan upstream). Dinyatakan eksplisit.

Estimasi dihitung dari body upstream final (setelah rewrite/injeksi),
yaitu yang benar-benar dikirim.

## Risks / Trade-offs

- Estimasi chars/4 meleset untuk JSON padat/gambar base64 — dinyatakan
  sebagai estimasi kasar; operator memilih nilai dengan margin.
- Semaphore per key/deployment dibuat ulang saat reload (counter
  in-flight baru) — attempt lama tetap memegang permit lamanya sampai
  selesai; tidak ada deadlock karena permit lama mati bersama task-nya.

## Open Questions

Tidak ada.
