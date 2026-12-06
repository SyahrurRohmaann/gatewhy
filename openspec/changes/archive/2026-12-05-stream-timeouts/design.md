# Design — Timeout TTFT & Idle Stream

## Context

Loop tunggu saat ini: `timeout(heartbeat, stream.next())` berulang;
timeout → yield `: ping`. Deadline dinamis per iterasi adalah
generalizasi alaminya:

- sebelum byte pertama: deadline = min(heartbeat, ttft_deadline)
  bila ttft aktif;
- setelah byte pertama: deadline = min(heartbeat, idle_deadline)
  bila idle aktif, di mana idle_deadline bergeser tiap byte baru.

## Decisions

### 1. Struktur `StreamTimeouts` diteruskan ke relay

```rust
struct StreamTimeouts { ttft: Option<Duration>, idle: Option<Duration> }
```

dibangun dari config snapshot per request (titik yang sama dengan
heartbeat dibaca). `rewrite_sse` menerima parameter baru.

### 2. Semantik deadline per iterasi tunggu

State relay: `started_at: Instant`, `last_byte_at: Option<Instant>`.

Tiap iterasi:
- `wait_budget = heartbeat`
- bila ttft aktif dan belum ada byte: `budget = min(budget, ttft - elapsed)`; budget ≤ 0 → TTFT terlampaui.
- bila idle aktif dan sudah ada byte: `budget = min(budget, idle - since_last_byte)`; ≤ 0 → idle terlampaui.
- `timeout(budget, next)`:
  - elapsed (Err) →
    - bila ttft/idle yang terlampaui (budget habis karena timeout
      aktif dan bukan heartbeat yang habis duluan): yield event
      error terminal terstruktur yang sudah ada, `break`
      (finished_normally tetap false → tanpa `[DONE]`, tanpa
      usage, guard drop tanpa sampel — konsisten).
    - else (heartbeat yang habis): yield `: ping`, continue
      (deadline dihitung ulang dari waktu yang sama).
  - chunk diterima → `last_byte_at = now` (byte pertama menandai
    TTFT terpenuhi).

Penentuan "timeout aktif yang habis" vs heartbeat: bila budget
terpilih berasal dari ttft/idle (lebih kecil dari heartbeat) dan
waktu habis → itu timeout-nya. Bila budget dari heartbeat →
ping. Edge: keduanya sama persis — timeout menang (dinyatakan:
kesalahan yang lebih informatif didahulukan).

### 3. Nol = mati, dinyatakan di validasi

0 bukan error untuk kedua knob (berbeda dengan heartbeat yang
wajib ≥1 karena heartbeat selalu aktif). Default 0 di
`UpstreamConfig::default` dan serde default — config lama tanpa
kunci ini berperilaku identik.

### 4. Framed mode ikut

Deadline berada di level tunggu byte berikutnya, sebelum cabang
framed/teks — berlaku untuk semua mode tanpa perubahan lain.

## Risks / Trade-offs

- TTFT terlalu pendek pada upstream lambat yang sah → error
  terminal lebih awal; itulah gunanya knob ini (operator menyetel),
  default mati melindungi perilaku lama.
- `: ping` selama menunggu TTFT dalam budget tetap keluar tiap
  interval heartbeat (klien tidak mengira koneksi mati) —
  konsisten dengan semangat streaming-hardening.
