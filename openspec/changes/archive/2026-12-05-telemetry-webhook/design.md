# Design — Exporter Webhook Generik

## Context

Satu titik pencatatan sudah ada: `UsageLogCtx::record`. Exporter
menempel di titik yang sama — tidak ada jalur record kedua.

## Decisions

### 1. Antrean terbatas + task latar, jalur request tidak menunggu

`tokio::sync::mpsc` berkapasitas `queue_capacity`; `try_send` di jalur
record — penuh berarti drop dengan hitungan drop (log warn per 1000).
Task latar `select!` antara event dan sinyal shutdown.

### 2. Payload netral, tanpa body/secret

Field angka + nama saja (sama persis dengan field event tracing yang
sudah ada, ditambah `ts_unix` dan `cost_micro_usd`). Tidak ada prompt,
body, atau token apa pun — dinyatakan di docs.

### 3. URL dari config, divalidasi saat load

`webhook_url` di-parse sebagai URL http/https absolut; tidak valid →
exporter mati dengan peringatan startup (reload dengan URL rusak
menolak config — pola validate-before-swap).

### 4. Timeout per pengiriman dari config (default 5 dtk)

Pengiriman yang timeout dihitung sebagai drop biasa (tidak di-retry).
