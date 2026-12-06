# Design — Usage Store, Harga, Biaya & Budget

## Context

Satu-satunya catatan usage hari ini adalah event `tracing`
`completion.usage` dari change usage-basic. Identitas klien dan
konteks lengkap sudah ada di `UsageLogCtx` saat record.

## Decisions

### 1. Store in-memory di `AppConfig`, agregat + ring terakhir

`UsageStore` (DashMap kunci `(client, alias, upstream_model)` →
agregat; `Mutex<VecDeque<UsageEvent>>` ring 1024). Dibangun ulang
kosong saat `AppConfig::new`; **dipertahankan melewati swap** (data
historis proses tidak hilang hanya karena reload config) — berbeda
dengan pool yang di-rebuild. Dinyatakan eksplisit: restart proses
mengosongkan store (persistensi adalah 4.5).

### 2. Harga dalam micro-USD integer, per upstream model

`[pricing]` map nama model upstream → `{prompt_per_1k_micro_usd,
completion_per_1k_micro_usd}`. Biaya per request dihitung dengan
pembulatan ke atas per komponen. Model tak dikenal berharga 0
(`priced=false` tercatat) agar agregatnya jujur mana yang tidak
tertaksir.

### 3. Budget ditegakkan sebelum attempt dari agregat identitas

Jumlahkan biaya semua agregat milik identitas; ≥ budget → 429
`budget_exceeded` + header `x-budget-*` (limit/remaining dalam
micro-USD). Pengecekan di gerbang yang sama dengan rate limit —
setelah allowlist, sebelum RPM (budget adalah batas uang, didahulukan).

### 4. Record adalah satu titik

`UsageLogCtx::record` kini juga menulis ke store + memotong biaya
ke agregat identitas. TPM rate limiting tetap dari jalur yang sama
(change sebelumnya) — tidak ada jalur pencatatan kedua.

## Risks / Trade-offs

- In-memory: restart menghapus histori — dinyatakan; Admin API 4.5
  memutuskan store persisten.
- Estimasi biaya model tak-terharga = 0 dapat menyembunyikan
  penggunaan mahal — mitigasi: flag `priced` di agregat dan docs
  menuntut entri harga untuk setiap model berbayar.
