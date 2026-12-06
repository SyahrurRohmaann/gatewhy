# Tasks — Override per-alias + auto-compact (7b)

## 1. Skema + resolusi

- [x] 1.1 `config.rs`: AliasProfile += `inject`, `system_prompt`, `allowed_client_names`, `parameters {defaults, maximums}`, `allow_streaming`, `allow_tools`, `auto_compact`, `keep_recent_turns`; env-ref untuk system_prompt alias; validasi (daftar kosong ditolak; keep_recent_turns ≥1; maximums ≥ 0)
- [x] 1.2 `ResolvedDeployment` += `alias_overrides` efektif + `effective_context_limit` (min rantai); resolusi di `resolve_deployment` dari alias profile alias-nya

## 2. Penerapan proxy

- [x] 2.1 Injeksi per-alias: keputusan per deployment (bool alias menang atas tabel lama; prompt khusus alias menang atas global) di build_body chat
- [x] 2.2 Guardrail: allowlist klien per alias (403), allow_streaming/allow_tools (400), maximums parameter (400) — di handler chat sebelum attempt; defaults parameter di build_body
- [x] 2.3 Limit konteks efektif di run_attempts; auto-compact dipanggil di build_body chat bila aktif & estimasi > limit (fungsi murni di prompt.rs)

## 3. Compact murni

- [x] 3.1 `prompt.rs::compact_messages`: blok tool tak terpisahkan; system + pertama + N terakhir dipertahankan; unit test lengkap semua kasus di atas

## 4. Test

- [x] 4.1 E2E injeksi: alias dengan inject=false tidak terinjeksi walau tabel lama true (dan sebaliknya); prompt khusus alias dipakai
- [x] 4.2 E2E guardrail: klien tak terdaftar → 403; stream:true pada alias allow_streaming=false → 400; tools pada allow_tools=false → 400; temperature di atas maximum → 400; default terisi bila klien tak mengirim
- [x] 4.3 E2E compact (di dalam test yang sama): riwayat panjang + limit kecil + auto_compact → upstream menerima body terpadat (system+pertama+terakhir); tanpa compact → 413 ter-cover test guard konteks lama yang tetap hijau

## 5. Verifikasi

- [x] 5.1 `cargo test` penuh hijau (96 unit + 75 e2e + golden + live skip)
- [x] 5.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 5.3 `cargo fmt --check` bersih
- [x] 5.4 `cargo build --release` berhasil
- [x] 5.5 Update docs (06-config alias profile, 11-roadmap, spec prompt-injection/proxy-routing/config)

## Workflow follow-up

- Archive setelah hijau; 7c (semantic cache) menyusul.
