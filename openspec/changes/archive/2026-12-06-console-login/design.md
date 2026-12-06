# Design — Login konsol + share publik

## Context

Konsol saat ini statis tanpa gerbang. Yang dibutuhkan bukan
sistem akun baru: gateway sudah punya dua jenis kredensial
(master + virtual keys) dengan `authenticate()` yang sama.
Sesi konsol adalah cara menerjemahkan kredensial itu menjadi
cookie browser tanpa pernah menyimpan token di cookie
(klik-jacking/token theft dari XSS tetap dibatasi HttpOnly +
isi cookie hanya id sesi acak).

## Decisions

### 1. Session store server-side di `AppConfig`

```rust
pub struct SessionStore { map: DashMap<String, SessionEntry> }
pub struct SessionEntry { identity_name: String, expires_at: Instant }
```

- `AppConfig.sessions: Arc<SessionStore>` dibuat di `new()`,
  **tidak** dibersihkan saat swap (sesi bertahan melewati hot
  reload — dinyatakan; kedaluwarsa 24 jam membatasi umur).
- Token sesi: 128-bit acak hex (pola `token_once` untuk client
  key yang sudah ada), dibandingkan persis (bukan secret
  jangka-panjang; keacakan adalah perlindungannya).
- `create(identity_name) -> token`, `lookup(token) -> Option<identity_name>`
  (sekalian prune kedaluwarsa yang teramati), `destroy(token)`.

### 2. Gerbang sebagai middleware route konsol

Route halaman + aset dibungkus satu router terpisah dan diberi
layer pemeriksa sesi:

- Bila header `Cookie` memuat `gw_session` yang lookup-nya hidup
  → lanjut.
- Selain itu → `302 Location: /login?next=<path+query>` (path asal
  di-encode; divalidasi lokal: harus diawali `/` dan bukan
  `//`, selain itu fallback `/`).
- API routes tidak ikut dibungkus — Bearer apa adanya.

`GET /login` publik (form). `POST /login` menerima
`application/x-www-form-urlencoded` field `token` (+ `next`),
menjawab 303 ke next yang aman dengan `Set-Cookie`:
`gw_session=<token>; HttpOnly; Path=/; SameSite=Lax; Max-Age=86400`
(+ `Secure` hanya bila request lewat HTTPS asli — gateway diasumsikan
di belakang TLS terminator yang sama; dinyatakan).

POST body dibatasi kecil (form login bukan permukaan data besar).

### 3. Logout

`POST /logout`: destroy sesi dari cookie, `Set-Cookie` expired,
303 ke `/login`.

### 4. Share publik

`handle_share_read` kehilangan pemeriksaan auth. Audit read
tetap dicatat dengan actor `public` (pembacaan tanpa identitas
tetap teramati, tanpa target sensitif selain id itu sendiri).
`?format=json` tetap.

### 5. Aksi admin dari browser tetap header-based

Form tulis di halaman Pool/Share tetap membaca token dari
input per tab dan mengirim `Authorization` — sesi cookie tidak
pernah cukup untuk mutasi Admin API (CSRF dengan demikian tidak
bisa memakai sesi untuk menulis; dinyatakan).
