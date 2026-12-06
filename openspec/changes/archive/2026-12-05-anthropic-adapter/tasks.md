# Tasks — Adapter Anthropic (5a)

## 1. Trait & adapter

- [x] 1.1 `provider/mod.rs`: trait `Provider` + `for_deployment` dari label provider; `provider/anthropic.rs`: build_request + translate_response + build_native_request — golden tests
- [x] 1.2 `provider/openai.rs` (passthrough default) — perilaku lama persis

## 2. Integrasi proxy

- [x] 2.1 `ForwardCtx.provider + dep + native_messages`; `forward` memakai adapter untuk URL/header/body; relay_json_translated menerjemahkan respons sebelum usage/model rewrite
- [x] 2.2 `stream:true` ke deployment anthropic → 400 `streaming_not_supported` sebelum upstream (di loop deployment)
- [x] 2.3 Route native `POST /v1/messages` (auth gateway, alias wajib → deployment anthropic, passthrough verbatim + usage record)

## 3. Test

- [x] 3.1 Golden (gateway/tests/golden_anthropic.rs + golden/anthropic/*.json): request OpenAI→Messages (system extraction, max_tokens `max_completion_tokens`, temperature, stop), response Messages→OpenAI (content gabung, stop_reason map, usage map); konten tak terdukung ditolak
- [x] 3.2 E2E: deployment anthropic via chat — fake Messages upstream menerima `x-api-key` (bukan Bearer) + bentuk Messages benar, klien menerima bentuk OpenAI dengan alias; stream:true → 400 tanpa upstream; native /v1/messages diteruskan verbatim

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (77 unit + 62 e2e + 4 golden + live-skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil (percobaan pertama rustc crash 0xc0000005 sesaat; kedua lulus)
- [x] 4.5 Update docs (04-api-contract messages native, 11-roadmap Tahap 5a)

## Workflow follow-up

- Archive setelah hijau; streaming anthropic di 5b.
