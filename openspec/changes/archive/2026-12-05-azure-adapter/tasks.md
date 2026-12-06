# Tasks — Adapter Azure OpenAI (5c)

## 1. Config

- [x] 1.1 `config.rs`: field `api_version`/`deployment_name` opsional pada skema deployment + validasi URL-aman; resolusi default (api_version `"2024-10-21"`, deployment_name dari `upstream_model`)

## 2. Adapter

- [x] 2.1 `provider/azure.rs`: `AzureProvider` — URL deployment+api-version, header `api-key`, body/response verbatim, `supports_streaming() = true`
- [x] 2.2 `provider/mod.rs`: route label `azure`

## 3. Test

- [x] 3.1 Golden URL: chat/completions, embeddings, completions (default & override api_version/deployment_name)
- [x] 3.2 E2E: fake Azure (route deployment-scoped) — header `api-key` tanpa Bearer, query `api-version` benar, body verbatim, streaming relay dengan rewrite model + usage tercatat

## 4. Verifikasi

- [x] 4.1 `cargo test` penuh hijau (78 unit + 64 e2e + 6 golden anthropic + 1 golden azure + live skip)
- [x] 4.2 `cargo clippy --all-targets -- -D warnings` bersih
- [x] 4.3 `cargo fmt --check` bersih
- [x] 4.4 `cargo build --release` berhasil
- [x] 4.5 Update docs (04-api-contract azure, 11-roadmap, config.example)

## Workflow follow-up

- Archive setelah hijau; Gemini (5d) menyusul.
