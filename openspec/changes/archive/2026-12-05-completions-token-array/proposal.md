# Proposal — Array Token-Id untuk Prompt Completions

## Why

Audit Tahap 2 menemukan penolakan yang terlalu ketat: `POST /v1/completions`
menolak `prompt` berbentuk array integer (token ids),-padahal dialek
legacy OpenAI menerimanya dan upstream meneruskannya. Gateway tidak
perlu memahami token — tugasnya hanya memvalidasi bentuk yang masuk
akal dan meneruskan. Penolakan ini adalah sisa keputusan sadar dari
change `completions-endpoint` yang kini dicabut karena tidak ada
alasan kuat mempertahankannya.

## What Changes

- Validasi `prompt` completions menerima: string non-kosong, array
  string non-kosong, **atau array integer non-kosong** (token ids).
- Array campuran (string + angka) tetap ditolak; bentuk lain tetap ditolak.
- Endpoint lain tidak berubah (embeddings/moderations tetap teks;
  responses tetap bentuk item apa pun).

## Out of Scope

- Validasi semantik token (jumlah, rentang vocab) — urusan upstream.

## Roadmap & ADR

- Tahap roadmap: Koreksi pasca-audit Tahap 2 (bukan tahap baru).
- ADR terdampak: tidak ada.

## Capabilities

### Modified Capabilities

- `proxy-routing`: bentuk `prompt` yang diterima completions diperluas ke array integer.

## Impact

- Kode: `gateway/src/prompt.rs` (helper validasi khusus completions), `gateway/src/proxy.rs`, `gateway/tests/e2e.rs`.
- API: kelonggaran validasi aditif; tidak ada yang sebelumnya diterima kini ditolak.
- Test: unit helper + e2e token-array diteruskan ke upstream.

## Verification

- [ ] `cargo test` hijau
- [ ] `cargo clippy -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
