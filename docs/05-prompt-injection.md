# 05 — Prompt injection operator

## Apa yang dilakukan kode (aktual)

`PromptEngine::upstream_body` (`prompt.rs`):

1. Resolve `model` klien → nama upstream via `models.aliases`. Gagal → `None`
   (handler memetakan ke `400 unknown model alias`).
2. `cfg.should_inject(upstream_model)`: **true bila ada alias yang ter-flag
   `true` di `[prompt.inject]` dan alias itu terpetakan ke upstream model
   tersebut.** Perhatikan: flag dikunci oleh *alias*, pencocokan dilakukan
   terhadap *nama upstream hasil resolve*.
3. Bila inject aktif **dan** prompt operator non-kosong (setelah `trim`):
   `merge_prompt` **menyisipkan** `{"role":"system","content":<prompt>}` di
   **index 0** — di atas system message klien mana pun. Tidak ada append,
   tidak ada newline-join; pesan asal klien utuh di belakangnya.
4. Field lain di body tidak disentuh. Tidak ada field internal yang bocor ke
   upstream (di-cover test: object hanya berisi field asal + perubahan ini).

Konsekuensi semantik yang harus disadari siapa pun yang mengubah kode ini:

- Urutan system message: `[operator, system-klien?, user, ...]`. Provider yang
  hanya menghormati system message pertama akan berperilaku berbeda dari
  provider yang menggabungkannya — tapi itu kontrak gateway, bukan bug.
- Prompt caching provider berbasis prefix: injeksi di index 0 mengubah prefix
  untuk semua request pada alias ter-flag. Itu disengaja; jangan "dioptimalkan"
  dengan memindah ke belakang tanpa change + ADR.

### Kasus tepi di kode hari ini

| Kasus | Perilaku aktual |
|---|---|
| Prompt kosong / whitespace | Injeksi mati total; body diteruskan utuh |
| Alias ter-flag tapi `messages` bukan array | Handler sudah menolak lebih dulu (`messages array required`); `upstream_body` juga mengembalikan `None` via `?` pada `as_array_mut` |
| Dua alias menunjuk upstream yang sama, satu ter-flag | Keduanya ter-inject (pencocokan per upstream model). Alias kedua ikut terpengaruh — sadari sebelum memakai alias duplikat seperti `GLM-Uncen`/`GLM.5.3-Flash` |
| Alias ter-flag menunjuk upstream yang tidak dipakai request mana pun | Tidak berpengaruh apa pun |

## ⚠️ Drift spec ↔ kode (wajib dibereskan lewat OpenSpec)

`openspec/specs/prompt-injection/spec.md` masih mendeskripsikan perilaku lama:
*"append prompt ke system message pertama yang ada"* (`content` asal + `\n` +
operator) dan *"insert di index 0 hanya bila tidak ada system message"*.

Kode dan test (`prompt.rs: operator_prompt_sits_at_index_zero_above_client_system`)
melakukan **insert di index 0 selalu**. Keduanya tidak bisa benar bersamaan.

Keputusan yang diambil dokumen ini: **kode + test adalah kebenaran perilaku
saat ini**; spec harus diperbarui lewat OpenSpec change kecil (perbarui
requirement + skenario, archive). Jangan mengubah kode untuk "mematuhi spec
lama" tanpa keputusan operator — perilaku index-0 adalah yang sudah teruji
dan dipakai produksi. Perbaikan spec ini adalah tugas pertama di
[11-roadmap.md](11-roadmap.md) tahap 0.

## Aturan perubahan di area ini

1. Mengubah posisi prompt, cara merge, atau kunci flag (alias vs upstream)
   = perubahan semantik → OpenSpec change wajib, termasuk update test di
   `prompt.rs` dan e2e `prompt_merged_and_alias_rewritten`.
2. Jangan pernah menyuntikkan prompt ke endpoint non-chat (models/healthz).
3. Isi prompt adalah data konfigurasi operator (`[prompt].system_prompt`),
   bukan kode. Reviewer tidak menilai isi prompt; reviewer menilai *mekanisme*
   injeksinya (scope per alias, no-op saat kosong, tidak bocor field internal).
