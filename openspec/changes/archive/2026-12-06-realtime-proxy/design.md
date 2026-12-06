# Design — Realtime WebSocket proxy

## Context

Axum 0.8 sudah membawa dukungan WebSocket di balik feature
`ws` (membutuhkan crate `tokio-tungstenite` untuk server dan
client). Gateway perlu: (1) upgrade sisi klien, (2) koneksi
client ke upstream, (3) forwarding dua arah. `tokio-tungstenite`
menyediakan keduanya (`accept_async`, `connect_async`).

## Decisions

### 1. Handler di modul baru `realtime.rs`

`pub async fn handle(State(state), ws: WebSocketUpgrade, headers, Query(params))`
— tetapi auth gateway saat ini terjadi di `route_request`
sebelum dispatch. Agar konsisten, route `/v1/realtime`
didaftarkan terpisah di router (seperti `/metrics`) dan handler
melakukan auth sendiri dengan helper yang sama
(`crate::auth::authenticate` + IP guardrail yang sama persis
seperti `route_request`). Dinyatakan sebagai duplikasi kecil
yang disengaja demi upgrade yang bersih.

Urutan:
1. Authenticate (401 bila gagal) + IP allowlist (403).
2. `model` query wajib; resolve deployments; allowlist model (403).
3. Pilih deployment OpenAI-compatible pertama yang eligible
   (has_available) dalam urutan strategi alias; dari pool-nya
   select satu key (permit hidup selama sesi).
4. Upgrade klien; connect upstream `ws(s)://{base}/v1/realtime?model={upstream}`
   dengan `Authorization: Bearer <key>`.
5. Split kedua socket; spawn dua task forwarding; task ketiga
   (atau forwarding upstream→klien) mengintip frame teks JSON
   untuk event `response.done` dan mencatat usage.

Kegagalan sebelum upgrade menghasilkan respons HTTP JSON biasa
(envelope yang ada). Kegagalan connect upstream setelah upgrade
klien berhasil → close klien dengan 1011 + satu frame teks error
JSON (dinyatakan; klien sudah ter-upgrade sehingga envelope HTTP
tidak lagi mungkin).

### 2. Forwarding

`tokio::select!` atas dua arah adalah pola yang benar tetapi
dengan dua socket yang di-split, forwarding upstream→klien
membutuhkan inspeksi usage — dilakukan di task yang sama
(tidak ada task ketiga; inspeksi adalah parse JSON murah hanya
untuk frame teks yang mengandung substring `"response.done"` —
parse penuh hanya bila substring cocok).

Close: frame Close dari salah satu sisi diteruskan lalu kedua
sisi ditutup; error transport di satu sisi membatalkan sisi lain
melalui `CancellationToken`-ekuivalen sederhana (`tokio::sync::watch`
atau `Notify` dari modul shutdown yang sudah ada — dipakai
semantik yang sama: berhenti bersama proses).

### 3. URL upstream mapping

`http://` → `ws://`, `https://` → `wss://`; path
`{base_url}/v1/realtime`; query `model=<upstream_model>`
URL-encoded minimal. Query lain dari klien **tidak** diteruskan
(dinyatakan — hanya `model` yang bermakna di gateway).

### 4. Usage

Parse frame teks: bila `type == "response.done"` dan
`response.usage` ada → `extract_usage` yang ada membaca shape
tersebut (input/output_tokens) — dicatat lewat `UsageLogCtx`
yang sama dengan jalur HTTP, stream=true (realtime adalah
streaming secara semantik). Satu record per event response.done.
