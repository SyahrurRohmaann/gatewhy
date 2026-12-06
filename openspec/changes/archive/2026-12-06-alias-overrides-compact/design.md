# Design — Override per-alias + auto-compact

## Context

Injeksi hari ini: `should_inject(upstream_model)` dari tabel
`[prompt.inject]` (alias → bool) + satu prompt global. Guard
konteks hari ini: `max_context_tokens` per deployment → 413.
7b menambahkan resolusi per-alias di atas keduanya tanpa
mengubah makna bentuk lama.

## Decisions

### 1. Resolusi override efektif di `ResolvedDeployment`

Field baru pada `ResolvedDeployment` (semua dari alias profile
alias yang sedang di-resolve, dengan deployment sebagai sumber
terakhir untuk knob yang memang milik deployment):

- `inject: Option<bool>` (alias profile)
- `alias_system_prompt: Option<SecretString>` (alias profile)
- `allowed_client_names: Option<Vec<String>>` (alias profile)
- `param_defaults`/`param_maximums` (alias profile; struct
  `ParameterLimits { temperature, top_p, max_output_tokens }`
  masing-masing sebagai field f64/u64 opsional)
- `allow_streaming: Option<bool>`, `allow_tools: Option<bool>`
- `auto_compact: bool` (default dari alias profile, false bila absen)
- `keep_recent_turns: u32` (default 4)
- `effective_context_limit: Option<u64>` = min dari
  {dep.max_context_tokens, dep.context_window_tokens,
  alias.context_window_tokens, model.context_window_tokens}
  yang ter-set (None bila tak satu pun).

Injeksi efektif untuk satu request chat dihitung di handler:
`inject_effective = dep.inject.or(alias-table lama)` — karena
build_body sudah per-deployment, keputusan injeksi dipindah dari
set upstream-model ke field deployment. Prompt yang dipakai:
`dep.alias_system_prompt` bila ter-set dan tak kosong, else
global. Perilaku lama identik bila alias profile absen.

### 2. Guardrail diterapkan di handler chat, sebelum attempt

Urutan di handler chat (setelah resolve deployments, sebelum
run_attempts):
- allowlist klien per alias: identitas (`self.identity.name`,
  master = "master") harus termasuk bila list ter-set → else
  403 `model_not_allowed`. Catatan: ini lapisan **tambahan** di
  atas allowlist model per klien yang sudah ada; keduanya harus
  lolos.
- streaming/tools: cek pada body klien mentah → 400.
- parameter maximums: `temperature`/`top_p` sebagai f64,
  `max_output_tokens` dan token-limit yang sudah ada
  (`max_tokens`/`max_completion_tokens`) — keduanya dibandingkan
  terhadap maximum bila disetel → 400 `parameter_out_of_range`.

Defaults parameter diterapkan di `build_body` per deployment
seperti injeksi (hanya field yang absen pada body klien).

### 3. Auto-compact sebagai fungsi murni `prompt.rs`

`compact_messages(messages: &[Value], keep_recent_turns: usize) -> Vec<Value>`

Algoritma:
1. Partisi pesan menjadi blok-blok tak terpisahkan: satu blok =
   pesan assistant yang memuat `tool_calls` beserta semua pesan
   `role == "tool"` yang mengikutinya; pesan lain = blok tunggal.
2. Blok yang harus selalu dipertahankan: blok yang seluruhnya
   system/developer, blok non-system pertama, dan
   `keep_recent_turns` blok terakhir.
3. Blok lain di tengah dibuang. Urutan relatif dipertahankan.

Dipanggil di build_body chat hanya bila `dep.auto_compact` dan
estimasi body > limit efektif; hasil compact diestimasi ulang di
run_attempts oleh guard yang ada (yang kini memakai limit
efektif) — jadi alur 413 tidak berubah bentuknya.

### 4. Limit efektif menggantikan cek langsung

Di `run_attempts`, guard konteks memakai
`dep.effective_context_limit` (None = tanpa cek). Ini
memperluas guard lama ke alias/model tanpa knob deployment —
perilaku hanya berubah bila operator menyetel knob baru.

## Risks / Trade-offs

- Compact dapat membuang konteks yang ternyata penting —
  itu risiko yang diterima operator saat mengaktifkan knob;
  dinyatakan di docs + log `context.compacted`.
- Allowlist per alias adalah denylist-by-default yang aman:
  daftar kosong = tolak semua (validasi menolak daftar kosong
  bila disetel agar tidak jadi jebakan senyap).
