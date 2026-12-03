# Arsitektur

## Skema database (PostgreSQL, crate `db`)

- **`guild_configs`** — `guild_id` (PK bigint), `announce_channel_id`,
  `mention_role_id` (nullable), `timezone`, `default_reminder_minutes`
  (int[], misal `{1440,60,10}`), `translate_languages` (text[], nullable).
- **`events`** — `id` (uuid PK), `guild_id` FK, `channel_id`,
  `creator_id`, `title`, `description`, `start_time_utc` (timestamptz),
  `recurrence` (enum: none/daily/weekly/monthly), `max_participants`
  (nullable int), `status` (scheduled/cancelled/completed), `created_at`.
- **`event_reminders`** — `id`, `event_id` FK, `offset_minutes`,
  `sent_at` (nullable); satu baris per tingkat pengingat (mendukung H-1
  hari, H-1 jam, H-10 menit sekaligus, dan "mulai sekarang" lewat
  `offset_minutes = 0`).
- **`event_rsvps`** — PK (`event_id`, `user_id`), `status`
  (yes/maybe/no), `responded_at`.
- **`event_translations`** — PK (`event_id`, `lang_code`), `title`,
  `description`; cache hasil terjemahan supaya tidak diterjemahkan ulang.

Migrasi berada di `crates/db/migrations/` dan dijalankan otomatis lewat
`sqlx::migrate!()` saat proses `bot` maupun `web` start — tidak ada
langkah migrasi manual terpisah saat deploy.

Setiap query yang menyentuh data per-server **wajib** memfilter
`guild_id` (lihat `crates/db/src/queries.rs`); ini satu-satunya mekanisme
isolasi multi-tenant di project ini, karena semua server Discord berbagi
satu database yang sama.

## Alur scheduler (`crates/bot/src/scheduler.rs`)

1. `tokio::time::interval` berjalan setiap 30 detik.
2. Transaksi `SELECT ... FOR UPDATE SKIP LOCKED` mengambil baris
   `event_reminders` yang jatuh tempo dan `sent_at IS NULL` — pola ini
   membuat scheduler aman dijalankan lebih dari satu instance sekaligus
   tanpa mengirim reminder dobel.
3. Bangun embed pengumuman; bila `guild_configs.translate_languages`
   diisi, terjemahkan judul/deskripsi lewat `crates/translate`
   (cache hasilnya ke `event_translations`, translate hanya saat cache
   belum ada).
4. Kirim embed ke `announce_channel_id`, tandai `sent_at = now()`.
5. Kalau tingkat `offset_minutes = 0` baru saja terkirim dan
   `events.recurrence != none`, hitung occurrence berikutnya dan insert
   baris `events` + `event_reminders` baru (recurring sederhana: tambah
   hari/minggu/~30 hari, bukan RFC5545 penuh).
6. HTTP 429 dari Discord dihormati lewat header `Retry-After` sebelum
   mengirim reminder berikutnya dalam batch yang sama.

## Alur OAuth2 dashboard (`crates/web`)

1. `GET /login` → redirect ke Discord OAuth2 authorize, scope
   `identify guilds`.
2. `GET /callback` → tukar `code` jadi access token, ambil identitas user
   dan daftar guild-nya dari Discord API, lalu ambil daftar guild yang
   boleh dikelola (`fetch_manageable_guilds` di `discord_api.rs`: guild
   tempat user punya izin Manage Server/Administrator **dan** bot sudah
   terpasang).
3. Sesi disimpan di memori proses (`AppState.sessions`, `HashMap` dengan
   token acak sebagai key) plus cookie `HttpOnly`/`SameSite=Lax`/`Secure`
   berisi token tersebut — bukan JWT, bukan tabel sesi di database.
4. Daftar guild yang bisa dikelola di-cache per sesi
   (`AppState.guild_cache`) dengan TTL 20 detik, supaya endpoint
   `/users/@me/guilds` milik Discord (yang rate limit-nya cukup ketat)
   tidak dipanggil berulang pada navigasi normal; bila Discord menolak
   dengan HTTP 429, dashboard jatuh ke cache terakhir yang masih ada
   (`verified_guilds` di `routes.rs`) daripada menolak akses pengguna.
5. Setiap aksi tulis (`POST /guild/:id/config`, `POST /guild/:id/events`,
   dst.) memanggil ulang `verify_guild_access` — bukan membaca dari
   cache login awal — supaya pencabutan role admin di Discord langsung
   berlaku, tanpa menunggu sesi berakhir.
6. `GET /logout` menghapus sesi dari `AppState.sessions` dan
   `AppState.guild_cache`, lalu menghapus cookie.

## Alur persetujuan admin & passkey (`crates/web/src/passkey.rs`)

Login Discord di atas hanyalah jalur **permintaan akses**, bukan jalur
login utama:

1. Saat `/callback` sukses, baris `dashboard_admins` dibuat/diupdate
   (`upsert_dashboard_admin_login`). Akun dengan `discord_user_id` yang
   cocok dengan `OWNER_DISCORD_ID` otomatis `is_owner = true` dan
   `approved = true`. Akun lain mulai dengan `approved = false`.
2. Sesi tetap dibuat meskipun belum disetujui (reaktif): `GET /` selalu
   mengecek ulang `dashboard_admins.approved` ke database di setiap
   request (tidak di-cache di sesi) — begitu pemilik menyetujui, reload
   halaman langsung menampilkan dashboard, tanpa perlu login ulang. Rute
   tulis/kelola server (`guild_dashboard`, `post_config`, `post_event`,
   `post_delete_event`, `/passkey/setup`, `/webauthn/register/*`) memanggil
   `require_approved` dengan pengecekan yang sama sebagai pintu masuk.
3. Pada permintaan baru (bukan login ulang oleh akun yang sudah pending),
   pemilik mendapat DM dari bot (`discord_api::send_dm`) berisi link ke
   `/admin/approvals`. Pemilik menyetujui/mencabut lewat form POST di
   halaman itu (`approve_dashboard_admin`/`revoke_dashboard_admin`, owner
   tidak bisa mencabut dirinya sendiri karena query dibatasi
   `is_owner = false`).
4. Saat disetujui, pemohon menerima DM dari bot. Saat dicabut, selain
   `approved` di-set `false`, semua token sesi aktif milik akun itu di
   `AppState.sessions`/`guild_cache` langsung dihapus — akses berakhir
   seketika, bukan menunggu sesi kedaluwarsa (24 jam).
5. Admin yang sudah disetujui bisa mendaftarkan passkey sendiri di
   `/passkey/setup` (`webauthn-rs`, ceremony registrasi disimpan sementara
   di `AppState.webauthn_reg_state`, keyed per token sesi). Login
   berikutnya bisa lewat passkey usernameless (`/webauthn/login/start`
   `+finish`, discoverable authentication, ceremony disimpan di
   `AppState.webauthn_auth_state` keyed per ceremony id acak) — halaman
   login mengutamakan ini, tombol "Request access with Discord" baru
   muncul setelah upaya passkey gagal/dibatalkan.
6. Login lewat passkey tidak memiliki access token OAuth2 baru (tidak lewat
   `/callback`), jadi `refresh_token` Discord yang disimpan di
   `dashboard_admins.discord_refresh_token` (ditangkap sejak login Discord
   pertama) dipakai untuk menukar access token baru
   (`discord_api::refresh_access_token`) setiap kali login passkey berhasil
   — Discord me-rotasi refresh token di setiap pemakaian, jadi nilai barunya
   selalu disimpan ulang ke database.
7. Pemetaan `discord_user_id` (u64) ↔ user handle `Uuid` yang diminta
   `webauthn-rs` bersifat deterministik (`auth::uuid_from_discord_id`/
   `discord_id_from_uuid`): 8 byte id Discord ditaruh di separuh awal UUID,
   sisanya nol — jadi tidak perlu tabel lookup tambahan.

Dashboard dirender dengan string HTML polos
(`crates/web/src/templates.rs`), bukan engine template seperti Askama,
untuk menjaga jumlah dependency tetap kecil. Teks antarmuka melalui
`crates/web/src/i18n.rs` (EN/ID), dipilih lewat cookie preferensi bahasa
yang terpisah dari cookie sesi login.
