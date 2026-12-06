# Design — Adapter Azure OpenAI

## Context

Azure OpenAI adalah dialek OpenAI yang sama untuk chat/embeddings/
completions, dengan dua perbedaan wire: path URL deployment-scoped
dengan query `api-version`, dan header `api-key`. Tidak ada translasi
body/response. Adapter ini adalah yang pertama yang *tidak*
mentranslasikan body — hanya URL + auth.

## Decisions

### 1. `api_version` & `deployment_name` sebagai field deployment opsional

- `api_version: Option<String>` — query param wajib Azure; default
  `"2024-10-21"` dinyatakan di kode dan dapat di-override.
- `deployment_name: Option<String>` — default dari `upstream_model`.
  Azure menamai deployment secara bebas (sering berbeda dari nama
  model), jadi operator perlu memisahkannya dari `upstream_model`
  yang dipakai untuk pricing/usage label.

Kedua field divalidasi URL-aman (tanpa `/`, `?`, `#`, spasi) saat
load config — gagal = config ditolak, seperti field deployment lain.

### 2. URL dibangun dari base_url deployment

`{base_url}/openai/deployments/{deployment_name}/{path}?api-version={api_version}`.
`base_url` deployment adalah resource root (mis.
`https://myres.openai.azure.com`). Tidak ada penambahan `/v1`.

### 3. Body & response verbatim, streaming passthrough

Azure menerima body OpenAI apa adanya (model sudah ditulis ulang ke
`upstream_model` oleh loop — untuk target Azure, operator sebaiknya
menyamakan `upstream_model` dengan nama deployment, atau memakai
`deployment_name` bila berbeda). Response identity. SSE memakai
mode passthrough yang sudah ada (5b): rewrite `model`, usage capture,
heartbeat — semua berlaku.

### 4. Auth `api-key` tanpa Bearer

Satu-satunya perbedaan header selain itu: `x-request-id` gateway
diteruskan seperti adapter lain.

## Risks / Trade-offs

- Default api-version bisa usang: dinyatakan sebagai default config,
  operator menimpa per deployment. Bukan kegagalan diam-diam.
- Path `responses`/`moderations` di Azure mengikuti pola deployment
  yang sama pada API version modern; gateway tidak memvalidasinya
  khusus (upstream yang menolak bila tidak didukung — FailFast
  passthrough yang sudah ada).
