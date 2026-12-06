# Design — Share persisten

## Context

Admin API yang ada bermutasi lewat swap tervalidasi dengan
catatan `memory-only`. Share berbeda: ia adalah **data**,
bukan konfigurasi aktif — jadi tidak masuk jalur swap config.
Store file JSON adalah pola yang sama dengan config TOML
(operator-owned files), tanpa dependensi DB baru.

## Decisions

### 1. Bentuk snapshot (`share.rs`)

```rust
pub struct ShareSnapshot {
    pub id: String,
    pub title: Option<String>,
    pub created_at_unix: u64,
    pub expires_at_unix: Option<u64>,
    pub created_by: String,
    pub aliases: Vec<ShareAlias>,
}
pub struct ShareAlias {
    pub alias: String,
    pub provider: Option<String>,       // label dialek, bukan secret
    pub upstream_model: String,
    pub base_url: String,
    pub deployments: Vec<ShareDeployment>, // name, weight, provider — TANPA keys
    pub context_window_tokens: Option<u64>,
    pub max_output_tokens: Option<u64>,
    pub strategy: String,
}
```

Dibangun dari `deployments_for(alias)` yang sudah ter-resolve
plus profil mentah untuk nama provider/model. **Tidak ada**:
keys (pool maupun provider), session_token, system_prompt
(global maupun alias), allowed_client_names boleh ikut? —
allowlist nama client adalah nama, bukan secret; tetapi demi
minimalisasi data, **tidak** disertakan (dinyatakan).

Serialisasi: serde_json pretty ke file. Baca: parse JSON;
file korup → share diperlakukan tidak ada (404) + log warn,
tidak pernah panic.

### 2. Store (`ShareStore`)

```rust
pub struct ShareStore { dir: PathBuf }
impl ShareStore {
    pub fn new(dir) -> Self
    pub fn put(&self, snap: &ShareSnapshot) -> io::Result<()>  // atomic tmp+rename
    pub fn get(&self, id: &str) -> Option<ShareSnapshot>       // None bila absen/korup/kedaluwarsa (cek expiry di sini dengan now)
    pub fn list(&self) -> Vec<ShareSummary>                    // dari nama file, parse ringkas
    pub fn revoke(&self, id: &str) -> bool
}
```

ID divalidasi format (32 hex lowercase) sebelum menyentuh
filesystem — path traversal mustahil (id dari URL tidak pernah
menjadi path mentah).

`AppConfig` memperoleh `pub share_store: Arc<ShareStore>` dari
`[share].data_dir` (default `./shares`). Direktori dibuat saat
pertama put (dan best-effort saat new); kegagalan tulis →
handler menjawab 500 terstruktur, bukan panic.

### 3. Handler

Di `admin.rs` mengikuti pola yang ada:
- `POST /_admin/v1/shares` — `AdminAccess::Write`.
  Body: `{aliases: [..] (wajib, tak kosong), title?, expires_in_days?}`.
  Alias tak dikenal → 400 `unknown_alias` (daftar semua yang
  valid tidak bocor ke non-admin karena endpoint ini Write-only).
- `GET /_admin/v1/shares` — `AdminAccess::Read`: daftar ringkas.
- `DELETE /_admin/v1/shares/{id}` — Write; 404 bila tak ada.
- `GET /share/{id}` — di `share.rs`, auth gateway biasa
  (authenticate + identity apa pun), tanpa syarat role.
  Query `format=json` → JSON snapshot; selain itu HTML statis
  yang diescape (semua nilai dari snapshot di-escape HTML).

Audit: create/revoke/read dicatat dengan target = id.

### 4. HTML render

Template string statis di `share.rs`: judul, tanggal buat/
kedaluwarsa, tabel per alias (upstream model, base_url,
deployments, strategy, context window). Escape wajib untuk
semua nilai yang berasal dari config (base_url/model adalah
input operator — perlakukan tetap sebagai teks tak tepercaya).

### 5. Kedaluwarsa

`expires_at_unix = created + days*86400` bila `expires_in_days`
disetel (>0; 0 = tanpa kedaluwarsa dinyatakan sebagai absen).
`get` mengembalikan None bila `now >= expires`.
