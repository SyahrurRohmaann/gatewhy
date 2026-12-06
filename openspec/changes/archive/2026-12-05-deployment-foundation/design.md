# Design — Fondasi Deployment

## Context

Hari ini: satu `[upstream].base_url` global, satu pool key global,
alias map `alias → upstream_model` tunggal. `PoolState` adalah satu
`DashMap` global. Handler memilih key dari pool global, lalu forward
ke `{base_url}/v1/{path}` dengan header key terpilih.

## Goals / Non-Goals

**Goals:**
- Alias dapat menunjuk banyak deployment (base_url/model/key berbeda).
- Config lama berperilaku identik bit-per-bit.

**Non-Goals:**
- Strategi seleksi antar-deployment (change berikutnya).
- Circuit breaker (berikutnya).

## Decisions

### 1. `Deployment` sebagai struct config terpisah, resolusi di `Config`

```toml
[models.deployments]
"fast" = [
  { name = "primary", base_url = "https://a.example", upstream_model = "m1", weight = 2, keys = [ { name = "k1", key = "env:K1", weight = 1 } ] },
  { name = "backup",  base_url = "https://b.example", upstream_model = "m2" },
]
```

`keys` per deployment bersifat opsional: deployment tanpa `keys`
memakai pool global (perilaku lama untuk deployment implisit; untuk
deployment eksplisit tanpa keys itu berarti berbagi pool global —
dinyatakan eksplisit di docs agar tidak mengejutkan).

### 2. Pool per deployment, dibuat saat rebuild

`PoolState` berevolusi dari satu map global menjadi map per deployment:
`DashMap<deployment_id, DashMap<keyhash, KeyState>>` dengan deployment
implisit global sebagai entri pertama yang selalu ada. `select` yang
ada menjadi `select_in(deployment)`; perilaku weighted-random tidak
berubah. `report`/`probe`/`snapshot_stats` menerima deployment id.

### 3. Pemilihan deployment di change ini: urutan daftar yang eligible

Handler meminta `config.deployments_for(alias) -> Vec<ResolvedDeployment>`
lalu memilih yang pertama yang pool-nya memiliki key available;
bila tidak ada yang eligible, error permukaan sama seperti pool kosong
hari ini (error terakhir / 503). Strategi weighted/round-robin/priority
penuh adalah change berikutnya yang mengganti pemilih ini.

### 4. Validasi di `Config::validate` (pola yang ada)

- deployments per alias ≥ 1 entri; nama unik per alias;
- `base_url`/`upstream_model` non-kosong; `weight >= 1` bila ada;
- keys deployment: nama non-kosong & unik di dalam deployment,
  secret non-kosong (aturan yang sama dengan pool global, ADR-0006
  tetap berlaku: referensi `env:` diresolve di load).

## Risks / Trade-offs

- Refactor `PoolState` menyentuh jalur yang teruji — mitigasi: seluruh
  suite lama harus hijau tanpa perubahan assertion; perilaku default
  (satu deployment implisit) harus identik.
- Dua sumber kebenaran untuk key (global vs per-deployment) dijembatani
  oleh deployment implisit yang selalu memakai pool global, sehingga
  model mentalnya tetap satu: setiap deployment punya pool sendiri,
  dan pool global adalah milik deployment implisit.

## Migration / Rollback

- Config lama valid apa adanya. Rollback: binary sebelumnya mengabaikan
  kunci `[models.deployments]`.
