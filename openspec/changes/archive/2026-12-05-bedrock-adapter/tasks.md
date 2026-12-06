# Tasks — Adapter Bedrock (5e)

## 1. SigV4 signer

- [x] 1.1 `provider/bedrock.rs`: HMAC-SHA256 di atas `sha2` + canonical request + signing key chain; `sign(...)` murni berparameter waktu; unit test melawan vektor AWS (signature ekuivalen `get-vanilla` untuk himpunan header adapter; RFC 4231 case 1+2 untuk HMAC; tanggal dari `amz_dates` teruji 3 instant)

## 2. Config

- [x] 2.1 `config.rs`: field `region`/`session_token` opsional pada deployment + validasi (region wajib bila provider=bedrock; keduanya URL-aman bila disetel — session_token hanya non-kosong); ResolvedDeployment membawa keduanya

## 3. Adapter

- [x] 3.1 `provider/bedrock.rs`: `translate_chat_request` (system/messages/inferenceConfig), `translate_converse_response` (output.message/stopReason/usage), `BedrockProvider` — URL `/model/{enc}/converse`, headers SigV4 via signer, pool key `ak:sk` (format salah → sentinel `__invalid_upstream_key__`), `supports_streaming() = false` (framing biner dinyatakan menyusul)
- [x] 3.2 `provider/mod.rs`: route label `bedrock`; `proxy.rs`: sentinel → 503 `upstream_key_malformed`

## 4. Test

- [x] 4.1 Golden: request.in/out, response.in/out Converse; modelId dengan `/` ter-encode `%2F` (unit test encoding)
- [x] 4.2 E2E: fake Bedrock menerima header SigV4 yang dapat diverifikasi ulang (test recompute signature dari header+body+key uji); body messages/system/inferenceConfig benar; `stream: true` → 400 `streaming_not_supported` tanpa upstream hit; pool key format salah → 503 `upstream_key_malformed`

## 5. Verifikasi

- [x] 5.1 `cargo test` penuh hijau (83 unit + 67 e2e + 6 golden anthropic + 1 golden azure + 6 golden gemini + 4 golden bedrock + live skip)
- [x] 5.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 5.3 `cargo fmt --check` bersih
- [x] 5.4 `cargo build --release` berhasil
- [x] 5.5 Update docs (04-api-contract bedrock, 06-config region/session_token, 11-roadmap, config.example)

## Workflow follow-up

- Archive setelah hijau; gerbang akhir Tahap 5 menyusul.
