# Proposal — Override per-alias lanjutan + auto-compact (Tahap 7b)

## Why

Fondasi 7a memberi profil alias dengan satu override (context
window). Operator butuh kemampuan mengatur per alias secara
detail: prompt injection khusus alias, batas parameter,
guardrail akses (siapa boleh memakai alias, apakah streaming/
tools diizinkan), dan penanganan konteks berlebih yang selama
ini hanya berhenti di 413.

## What Changes

### AliasProfile diperluas (semua opsional, default = warisan)

- `inject: Option<bool>` — injeksi prompt operator untuk alias
  ini. Absent = perilaku lama (`[prompt.inject]` per upstream
  model). Bila disetel, menang atas tabel lama untuk alias ini.
- `system_prompt: Option<SecretString>` — prompt operator khusus
  alias; bila disetel dipakai menggantikan `[prompt].system_prompt`
  global untuk alias ini (tapi hanya bila injeksi aktif).
  Mendukung `env:` seperti field secret lain.
- `allowed_client_names: Option<Vec<String>>` — allowlist nama
  identitas klien (termasuk `"master"`) yang boleh memakai alias
  ini. Absent = semua identitas yang lolos allowlist model
  kliennya sendiri. Penolakan = 403 `model_not_allowed`
  (envelope yang sama dengan allowlist klien).
- `parameters` — batas sampling opsional:
  `temperature`/`top_p` (f64), `max_output_tokens` (u64):
  - `defaults`: nilai yang disetel pada body upstream bila klien
    tidak mengirimnya;
  - `maximums`: nilai klien yang melebihi batas ditolak 400
    `parameter_out_of_range` (tidak pernah diklam diam-diam).
  Diterapkan hanya pada chat completions (permukaan yang membawa
  parameter ini).
- `allow_streaming: Option<bool>` (default true) — false →
  `stream:true` ke alias ini ditolak 400 `streaming_disabled`
  sebelum upstream.
- `allow_tools: Option<bool>` (default true) — false → body
  dengan `tools` non-kosong ditolak 400 `tools_disabled`.
- `auto_compact: Option<bool>` (default false) + `keep_recent_turns`
  (default 4, ≥1 bila disetel dengan compact aktif… — validasi:
  keep_recent_turns ≥ 1 selalu bila disetel) — lihat di bawah.

### Context window efektif + auto-compact

- Limit konteks efektif per deployment = **minimum** dari semua
  knob yang disetel di rantai: `max_context_tokens` deployment,
  `context_window_tokens` deployment/alias/model. Absen semua =
  tanpa batas (perilaku lama).
- Sebelumnya, melewati batas = 413 `context_too_large` langsung.
  Kini, bila alias mengaktifkan `auto_compact`, body chat
  **dipadatkan dulu** sebelum keputusan 413:
  - pertahankan semua pesan `system`/`developer` di posisi asalnya
    relatif terhadap blok yang dipertahankan;
  - pertahankan pesan pertama non-system (user pertama);
  - pertahankan `keep_recent_turns` turn terakhir;
  - buang turn tengah tertua;
  - **jangan pisahkan** pasangan `tool` call/result (assistant
    dengan `tool_calls` dan tool-result berikutnya diperlakukan
    satu blok tak terpisahkan);
  - estimasi tetap `ceil(json_chars/4)` atas body final.
  Bila setelah compact masih melewati batas → 413 yang sama.
  Pemadatan dicatat di log terstruktur (`context.compacted` dengan
  jumlah pesan dibuang) — tidak ada header baru di 7b (dinyatakan).
- Auto-compact hanya untuk chat completions di 7b; endpoint lain
  tetap 413 langsung (dinyatakan).

## Out of Scope

- Ringkasan berbasis model (summarization) — ditolak sadar di
  keputusan operator; drop deterministik yang dipakai.
- Guardrail konten (PII/moderasi/injection detection) — tetap
  dinyatakan belum (butuh model eksternal; Tahap 4 sudah mencatat).
- Override untuk embeddings/responses/completions — chat saja di 7b.

## Roadmap & ADR

- Tahap roadmap: Tahap 7 langkah b.
- ADR: ADR-0010 (tidak berubah; ini pengisian knob-nya).

## Capabilities

### Modified Capabilities

- `config`: field AliasProfile baru + validasi.
- `prompt-injection`: injeksi per-alias (bool + prompt khusus).
- `proxy-routing`: guardrail akses/parameter per alias, limit konteks
  efektif, auto-compact.

## Impact

- Kode: `config.rs` (AliasProfile + ResolvedDeployment membawa
  override efektif), `prompt.rs` (compact murni + unit test),
  `proxy.rs` (penerapan guardrail + compact di build_body chat +
  limit efektif di run_attempts).
- Test: unit compact (pasangan tool utuh, first+recent dipertahankan,
  system dipertahankan), unit resolusi override; e2e: injeksi
  per-alias menang atas tabel lama, parameter default/maximum,
  allowlist klien per alias 403, streaming/tools ditolak,
  auto-compact mengirim body terpadat ke upstream & 413 bila tetap
  berlebih.

## Verification

- [x] `cargo test` hijau
- [x] `cargo clippy -- -D warnings` bersih
- [x] `cargo fmt --check` bersih
- [x] `cargo build --release` berhasil
