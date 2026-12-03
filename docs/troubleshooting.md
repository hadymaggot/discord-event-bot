# Troubleshooting

## "Invalid OAuth2 redirect_uri" saat login dashboard

`WEB_BASE_URL` di `.env` tidak cocok **karakter demi karakter** dengan
salah satu redirect URI yang didaftarkan di Discord Developer Portal
(tab **OAuth2 > Redirects**) — termasuk skema (`https://`) dan tanpa
trailing slash. Samakan kedua nilai tersebut, lalu restart service `web`.

## Dashboard menampilkan "No servers you can manage were found here"

Kemungkinan penyebab, urut dari yang paling sering:

1. Bot belum benar-benar terpasang di server Discord tersebut — pastikan
   Anda meng-install lewat link yang dihasilkan dari **OAuth2 > URL
   Generator** (scope `bot` + `applications.commands`), bukan hanya login
   dashboard.
2. Anda login dengan akun Discord yang tidak punya izin **Manage
   Server**/**Administrator** di server yang dimaksud.
3. Discord sedang me-rate-limit endpoint `/users/@me/guilds` (HTTP 429).
   Dashboard sudah punya cache fallback 20 detik untuk kasus ini
   (lihat `verified_guilds` di `crates/web/src/routes.rs` dan
   [docs/arsitektur.md](arsitektur.md)) — tunggu beberapa saat lalu muat
   ulang. Kalau tetap terjadi terus-menerus, cek log `web`:
   ```bash
   docker compose logs -f web
   ```
   Baris `failed to refresh manageable guilds (likely rate-limited by
   Discord)...` mengonfirmasi penyebabnya.

## Event reminder tidak terkirim

Cek log proses `bot`:

```bash
docker compose logs -f bot
```

- Pastikan `announce_channel_id` di `guild_configs` masih menunjuk ke
  channel yang masih ada dan bot masih punya izin **Send Messages** +
  **Embed Links** di channel tersebut.
- Scheduler berjalan setiap 30 detik; reminder dengan `offset_minutes`
  yang sudah lewat seharusnya terkirim pada siklus berikutnya, bukan
  langsung — ini normal, bukan bug.
- Kalau Discord membalas HTTP 429 saat mengirim banyak reminder sekaligus
  (misalnya banyak server memicu reminder di waktu yang hampir sama),
  bot menghormati header `Retry-After` sebelum mencoba lagi; reminder
  akan terkirim, hanya tertunda.

## Terjemahan pengumuman tidak muncul/gagal

- Pastikan field bahasa terjemahan di `/event-setup` atau dashboard
  berisi kode bahasa yang valid untuk LibreTranslate, dipisah koma
  (misalnya `en,ja`), bukan nama bahasa penuh.
- Cek service `libretranslate` sudah `healthy`:
  ```bash
  docker compose ps libretranslate
  ```
- Hasil terjemahan di-cache di `event_translations`; kalau ingin
  memaksa terjemahan ulang setelah mengubah daftar bahasa, hapus baris
  yang relevan di tabel tersebut (lewat `psql` ke container `postgres`).

## Migrasi database gagal saat startup

Migrasi dijalankan otomatis oleh `bot`/`web` lewat `sqlx::migrate!()`.
Kalau startup gagal dengan error migrasi:

- Pastikan container `postgres` sudah `healthy` sebelum `bot`/`web`
  start (`depends_on` dengan `condition: service_healthy` di
  `docker-compose.yml` seharusnya sudah menangani ini).
- Jangan edit file di `crates/db/migrations/` yang sudah pernah
  dijalankan di database produksi — tambahkan migrasi baru, jangan ubah
  yang lama, karena `sqlx` melacak migrasi yang sudah diterapkan lewat
  checksum.

## Container `web` atau `bot` terus `restarting` setelah deploy

Cek log untuk error startup yang spesifik:

```bash
docker compose logs --tail 100 web
docker compose logs --tail 100 bot
```

Penyebab paling umum: `.env` di server produksi belum diisi lengkap
(`DISCORD_BOT_TOKEN`, `DATABASE_URL`, dsb. kosong atau salah format), atau
`DATABASE_URL` tidak cocok dengan `POSTGRES_PASSWORD` yang dipakai
container `postgres`. Pipeline `deploy.yml` (lihat
[docs/deployment.md](deployment.md)) sudah memverifikasi status container
setelah setiap deploy dan akan menggagalkan job Actions kalau kondisi ini
terjadi, lengkap dengan potongan log di output job-nya.
