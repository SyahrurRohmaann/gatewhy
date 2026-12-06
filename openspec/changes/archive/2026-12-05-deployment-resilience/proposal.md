# Proposal — Resiliensi Deployment: Circuit Breaker & Timeout

## Why

Tahap 3 langkah terakhir. Hari ini deployment yang upstream-nya mati
tetap dicoba pada setiap request (hanya cooldown per-key yang
melindunginya sebagian), dan timeout hanya global. Tambahan yang
dituntut roadmap: circuit breaker per deployment dan timeout per model.

## What Changes

- **Circuit breaker per deployment**: kegagalan beruntun
  (`failure_threshold`, default 5) membuka sirkuit deployment selama
  `open_secs` (default 30). Deployment terbuka tidak eligible.
  Setelah jendela lewat, satu probe (request nyata berikutnya)
  menutupnya bila berhasil, membuka lagi bila gagal. Sukses me-reset
  hitungan. Konfigurasi per deployment opsional:
  `circuit = { failure_threshold, open_secs }`.
- **Timeout per deployment**: override opsional `request_timeout_secs`
  dan `connect_timeout_secs` per deployment, diterapkan sebagai
  timeout per-request reqwest (bukan rebuild client). Tanpa override:
  nilai global `[upstream]`.
- **TTFT/idle stream timeout dinyatakan sebagai batas**: tidak
  diimplementasikan di change ini (butuh deadline level-stream);
  heartbeat SSE yang sudah ada adalah mitigasi parsialnya. Dicatat
  eksplisit di docs/ADR, bukan fitur setengah jadi.

## Out of Scope

- TTFT/idle timeout level-stream (dinyatakan sebagai batas).
- Metrik least_busy/lowest_latency (Tahap 4).

## Roadmap & ADR

- Tahap roadmap: Tahap 3, langkah 3 (resiliensi) — penutup Tahap 3.
- ADR: ADR-0007 poin 4 (breaker) dan 5 (timeout per deployment).

## Capabilities

### Modified Capabilities

- `key-pool`: eligibility deployment kini juga mempertimbangkan keadaan sirkuit.
- `config`: kunci breaker + timeout per deployment pada skema Deployment.
