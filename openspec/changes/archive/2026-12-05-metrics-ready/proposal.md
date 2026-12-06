# Proposal — Prometheus /metrics + /ready (Tahap 4.4)

## Why

Observabilitas kini berhenti di log teks/JSON dan store in-memory yang
tidak dapat ditanya dari luar. Tahap 4 poin 4 menuntut ekspos
Prometheus dan readiness yang sebenarnya (bukan sekadar liveness):
`/ready` harus menjawab "bisakah gateway melayani sekarang?" berdasarkan
pool yang eligible, bukan "apakah proses hidup?".

## What Changes

- `GET /metrics` (tanpa auth, seperti `/healthz` — untuk scraper lokal;
  dinyatakan sebagai batas deployment): teks format Prometheus dari
  store + pool snapshot:
  - `gatewhy_requests_total{client,alias,upstream_model}` counter
  - `gatewhy_tokens_total{client,alias,upstream_model,kind="prompt|completion|total"}`
  - `gatewhy_cost_micro_usd_total{client,alias,upstream_model}`
  - `gatewhy_pool_keys{deployment,state="available|cooldown|retired"}` gauge
  - `gatewhy_circuit_open{deployment}` gauge 0/1 (dari breaker state bila terekspos)
- `GET /ready` (tanpa auth): 200 `ready` bila ≥1 deployment memiliki
  key available; selain itu 503 `not ready` ber-envelope. Berbeda
  dari `/healthz` (liveness murni) secara semantik dan terdokumentasi.
- Request ID penuh: sudah ada (change request-id-logging) — change ini
  hanya menambahkannya ke record metrics tidak diperlukan; verifikasi
  tetap ada sebagai bagian audit poin ini.

## Out of Scope

- OpenTelemetry/exporter (poin 8), alerting.
- Proteksi token untuk /metrics (dinyatakan sebagai batas; dapat
  ditambah lewat Admin API bila terekspos jaringan tak tepercaya).

## Roadmap & ADR

- Tahap roadmap: Tahap 4 poin 4.
- ADR terdampak: tidak ada.

## Capabilities

### Modified Capabilities

- `proxy-routing`: endpoint observability /metrics dan /ready.

## Impact

- Kode: `gateway/src/metrics.rs` baru (render teks murni + handler),
  `gateway/src/lib.rs` (routes), `gateway/src/proxy.rs` (dispatch /
  readiness memakai pool.has_available lintas deployment dari config aktif).
- API: dua route GET baru tanpa auth.
- Dependensi: **tidak ada baru** (format Prometheus ditulis tangan —
  permukaan kecil dan stabil).
- Test: unit render metrik (format, escaping label), e2e (/ready berubah
  setelah semua key cooldown; /metrics memuat counter setelah request).

## Verification

- [ ] `cargo test` hijau
- [ ] `cargo clippy -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
