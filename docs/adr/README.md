# ADR — Architecture Decision Records

Keputusan arsitektur yang mengikat. Mengubah keputusan di sini butuh ADR baru
yang menandai "Supersedes ADR-XXXX" — bukan edit diam-diam.

| ADR | Judul | Status |
|---|---|---|
| [0001](0001-single-crate-modules.md) | Satu binary crate dengan modul flat | Accepted |
| [0002](0002-openai-compatible-only.md) | Hanya dialek OpenAI ke upstream (tanpa translasi format) | Accepted |
| [0003](0003-pool-snapshot-select-report.md) | Seleksi pool: snapshot + report, tanpa lock lintas network call | Accepted |
| [0004](0004-hot-reload-validate-before-swap.md) | Hot reload TOML: validasi sebelum swap, pertahankan lama saat rusak | Accepted |
| [0005](0005-sse-passthrough-model-rewrite-only.md) | SSE passthrough per baris; satu-satunya transformasi = field `model` | Accepted |
| [0006](0006-secret-management.md) | Manajemen secret: referensi `env:VAR`, tipe `SecretString`, constant-time auth | Accepted |
| [0007](0007-deployment-routing.md) | Deployment & strategi routing (merevisi ADR-0002 sebagian, memperluas ADR-0003) | Accepted |
| [0008](0008-per-model-key-policy.md) | Policy per-model per-apikey: steps, concurrency, context window | Accepted |
| [0009](0009-provider-adapters.md) | Provider adapter & translasi wire-format (merevisi ADR-0002 terbatas) | Accepted |
| [0010](0010-provider-model-alias-profiles.md) | Profil provider/model/alias: satu base_url banyak key, satu model banyak alias (melengkapi ADR-0007/0008) | Accepted |
