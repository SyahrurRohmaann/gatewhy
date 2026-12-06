# Proposal — Exporter Webhook Generik (Tahap 4.8, langkah pertama)

## Why

Roadmap Tahap 4 poin 8: "OpenTelemetry + exporter (webhook generik dulu;
Langfuse/dll kemudian)". Change ini adalah langkah webhook generik itu:
setiap record usage selesai juga diteruskan sebagai satu JSON POST ke
URL yang dikonfigurasi operator — formatnya netral (bukan format
eksportir vendor mana pun), antreannya terbatas, dan kegagalannya
tidak pernah memengaruhi jalur request.

## What Changes

- Konfigurasi opsional `[telemetry] { webhook_url?, timeout_secs=5, queue_capacity=256 }`.
- Pada setiap `record` usage yang selesai, satu event JSON
  `{ts, request_id, client_name, model, upstream_model, key_name,
  stream, status, prompt_tokens, completion_tokens, total_tokens,
  cost_micro_usd, priced}` dimasukkan ke antrean latar.
- Task latar mengirim POST per event dengan timeout; antrean penuh →
  event dibuang (counter log `warn!` ter-governor: sekali per 1000 drop),
  jalur request tidak pernah menunggu pengiriman.
- Bila `webhook_url` absen/tidak valid saat load → exporter mati
  (perilaku lama), diperingatkan sekali di startup.

## Out of Scope

- Format OTLP dan SDK OpenTelemetry penuh (vendor kemudian).
- Retries persisten / dead-letter (fire-and-forget untuk observabilitas).

## Roadmap & ADR

- Tahap roadmap: Tahap 4 poin 8 (langkah webhook generik; OTLP/vendor menyusul).
- ADR terdampak: tidak ada.

## Capabilities

### Modified Capabilities

- `proxy-routing`: record usage juga diteruskan ke webhook latar bila dikonfigurasi.

## Impact

- Kode: modul baru `gateway/src/telemetry.rs`, `config.rs`, `proxy.rs` (record memanggil enqueue), `main.rs` (spawn task).
- API: tidak ada perubahan permukaan klien.
- Test: unit antrean (enqueue tak pernah blokir, drop saat penuh), e2e (fake webhook HTTP menerima event JSON setelah satu request).

## Verification

- [ ] `cargo test` hijau
- [ ] `cargo clippy -- -D warnings` bersih
- [ ] `cargo fmt --check` bersih
- [ ] `cargo build --release` berhasil
