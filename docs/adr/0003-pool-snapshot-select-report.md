# ADR-0003 — Seleksi pool: snapshot + report

- Status: Accepted
- Konteks: Seleksi key tidak boleh memblokir request lain. Design awal sempat
  mempertimbangkan pola "pop key dari pool, kembalikan setelah panggilan"
  (put-aside) dan `Mutex<Vec<Key>>` yang dipegang lintas panggilan.

## Keputusan

`PoolState` berbasis `DashMap<hash, KeyState>`. `select()` mengembalikan
snapshot milik pemanggil (`SelectedKey`); pemanggil melakukan panggilan
upstream tanpa memegang lock apa pun, lalu melaporkan hasil lewat
`report(hash, Outcome)`.

Tidak ada kunci (DashMap shard guard) yang hidup melewati `.await`.

## Konsekuensi

- Dua request paralel dapat memilih key yang sama — diterima; pool adalah
  rotasi probabilistik weighted-random, bukan semaphore konkurensi.
- Snapshot Vec per seleksi berbiaya mikro pada ukuran pool saat ini (< 50 key).
- Perubahan state hanya lewat `report`/`probe`/`rebuild` — satu pintu masuk,
  mudah diaudit.
