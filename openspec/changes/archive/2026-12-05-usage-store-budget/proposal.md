# Proposal — Usage Store, Harga, Biaya & Budget (Tahap 4.3)

## Why

Usage kini dicatat sebagai event log sesaat — hilang saat proses
restart dan tidak dapat ditanya. Tahap 4 poin 3 menuntut store yang
dapat diagregasi, tabel harga per model, biaya per request, dan budget
per key/klien yang menegakkan batasnya. Change ini adalah fondasi
data untuk Admin API (4.5) dan metrics (4.4 membaca store yang sama).

## What Changes

- **Store in-memory** `UsageStore` di `AppConfig`: agregat per
  `(client_name, alias, upstream_model)` berisi jumlah request,
  prompt/completion/total tokens, dan biaya mikro-USD terhitung.
  Event per-request juga disimpan sebagai ringkasan terakhir per
  kombinasi (bukan log mentah tanpa batas — dibatasi window terakhir
  N=1024 event untuk inspeksi).
- **Tabel harga** config `[pricing] "<upstream_model>" = { prompt_per_1k_usd_micro, completion_per_1k_usd_micro }`
  (micro-USD integer; model tanpa entri berharga 0 dan tercatat
  sebagai `priced=false` di agregatnya).
- **Biaya per request** dihitung saat record usage:
  `cost = ceil(prompt/1000)*price_prompt + ceil(completion/1000)*price_completion`
  dalam micro-USD integer (pembulatan ke atas per komponen, dinyatakan).
- **Budget**: `budget_usd_micro` opsional per client key (dan master
  lewat `[auth].budget_usd_micro`): sebelum attempt, bila agregat
  biaya identitas ≥ budget → 429 `budget_exceeded` tanpa upstream.
  Budget adalah batas keras kumulatif sejak proses start (bukan
  bulanan — window bulanan adalah milik store persisten 4.5).

## Out of Scope

- Persistensi ke disk/DB (keputusan store penuh di 4.5 Admin API;
  di sini in-memory by design dan dinyatakan).
- Webhook/alert saat mendekati budget.

## Roadmap & ADR

- Tahap roadmap: Tahap 4 poin 3.
- ADR terdampak: tidak ada.

## Capabilities

### Modified Capabilities

- `config`: skema pricing + budget.
- `proxy-routing`: penegakan budget sebelum attempt; biaya pada record usage.

## Impact

- Kode: modul baru `usage.rs`, `config.rs`, `proxy.rs`.
- API: error baru 429 `budget_exceeded` hanya bila budget disetel.
- Test: unit (perhitungan biaya, agregat, budget gate), e2e (budget kecil terlampaui → request berikutnya 429 tanpa upstream).

## Verification

- [ ] `cargo test` hijau
- [ ] `cargo clippy -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
