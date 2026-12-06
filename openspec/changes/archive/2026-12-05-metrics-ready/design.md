# Design — Prometheus /metrics + /ready

## Context

Data yang dibutuhkan sudah ada: agregat `UsageStore`, snapshot pool
per (deployment,key) dengan state available/cooldown/retired, dan
breaker state per deployment. Yang belum ada adalah permukaan
membacanya.

## Decisions

### 1. Render teks Prometheus murni, tanpa crate metrics

Format teks Prometheus adalah stabil dan kecil; menulisnya langsung
menghindari dependensi registry global. Label values di-escape sesuai
spesifikasi (`\`, `"`, newline). Urutan metric deterministik
(terurut kunci) agar output dapat di-diff di test.

### 2. `/ready` = ada deployment eligible di config aktif

Iterasi semua alias terkonfigurasi (aliases + deployments eksplisit):
ready bila ≥1 deployment-nya `pool.has_available(dep_id)`. Semantik
sengaja berbeda dari `/healthz` (liveness): kesiapan melayani.
Tanpa alias sama sekali → tidak ready (503) — benar secara operasional.

### 3. Tanpa auth (dinyatakan)

Keduanya dimaksudkan untuk scraper/probe lokal di jaringan tepercaya
sama seperti `/healthz` yang sudah ada. Dokumen menyatakan jangan
ekspos langsung ke internet tanpa proteksi tambahan di depan.

### 4. Circuit gauge dari breaker state

`gatewhy_circuit_open{deployment}` membaca `breakers` — perlu accessor
kecil di PoolState (`circuit_open(dep_id) -> bool`) agar metrics tidak
mengintip DashMap internal.

## Risks / Trade-offs

- Label cardinality dari nama klien/model: nama berasal dari config
  operator (terbatas), bukan input klien bebas — risiko ledakan
  kardinalitas minimal dan dinyatakan.

## Open Questions

Tidak ada.
