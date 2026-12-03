**<img src="https://flagcdn.com/id.svg" width="18" alt="ID"> Indonesia** · [<img src="https://flagcdn.com/gb.svg" width="18" alt="EN"> English](README.en.md)

# Bot Event Discord (Rust) + Dashboard Web

![License](https://img.shields.io/badge/License-MIT-blue?style=flat)
![Rust](https://img.shields.io/badge/Rust-stable-orange?style=flat&logo=rust&logoColor=white)
![Docker](https://img.shields.io/badge/Docker-Compose-2496ED?style=flat&logo=docker&logoColor=white)
[![CI](https://img.shields.io/github/actions/workflow/status/hadymaggot/discord-event-bot/ci.yml?branch=main&style=flat&label=CI)](https://github.com/hadymaggot/discord-event-bot/actions/workflows/ci.yml)
[![Deploy](https://img.shields.io/github/actions/workflow/status/hadymaggot/discord-event-bot/deploy.yml?branch=main&style=flat&label=Deploy)](https://github.com/hadymaggot/discord-event-bot/actions/workflows/deploy.yml)

Bot Discord dinamis untuk notifikasi event multi-server, ditulis dengan Rust
(`serenity` + `poise`), dilengkapi dashboard web (Axum) untuk mengatur event
dan konfigurasi server tanpa harus lewat slash command. Semua komponen
berjalan lewat Docker Compose — tidak perlu memasang Rust secara lokal.

- RSVP lewat tombol (Hadir/Mungkin/Tidak Hadir), reminder berlapis, dan event
  berulang sederhana.
- Dashboard web dengan login OAuth2 Discord, re-verifikasi izin di setiap
  aksi tulis, dan toggle bahasa EN/ID.
- Fitur translator pengumuman event, self-hosted lewat LibreTranslate
  (gratis selamanya, tanpa API key).
- Isolasi multi-tenant penuh: satu database PostgreSQL dipakai bersama oleh
  semua server Discord yang meng-install bot, difilter `guild_id` di setiap
  query.

## Arsitektur

| Komponen | Isi |
|---|---|
| `crates/db` | Migrasi SQL, model, dan query SQL (parameterized) yang dipakai bersama oleh `bot` dan `web`. |
| `crates/translate` | Trait `Translator` + implementasi `LibreTranslateClient` (self-hosted, gratis selamanya). |
| `crates/bot` | Proses gateway Discord: slash command, tombol RSVP, dan scheduler background (reminder + event berulang). |
| `crates/web` | Dashboard Axum: login OAuth2 Discord, atur konfigurasi server, buat/batalkan event, EN/ID toggle. |

Database: PostgreSQL self-host, satu sumber data yang dibaca/ditulis oleh
`bot` maupun `web` — perubahan dari dashboard langsung dipakai scheduler,
tanpa perlu restart bot.

## Mulai cepat

```bash
git clone https://github.com/hadymaggot/discord-event-bot.git
cd discord-event-bot
cp .env.example .env
# isi .env sesuai "Langkah Setup" di bawah
docker compose up --build
```

## Langkah Setup

### 1. Buat Discord Application

1. Buka [Discord Developer Portal](https://discord.com/developers/applications) → **New Application**.
2. Tab **Bot**: klik **Reset Token** untuk mendapat `DISCORD_BOT_TOKEN`, lalu
   aktifkan **Public Bot** (supaya bisa di-invite ke server lain).
3. Tab **OAuth2 > General**: catat `DISCORD_CLIENT_ID` dan `DISCORD_CLIENT_SECRET`.
4. Tab **OAuth2 > Redirects**: tambahkan redirect URI dashboard, misalnya
   `https://<hostname-cloudflare-tunnel-anda>/callback` (sesuaikan dengan
   `WEB_BASE_URL` di `.env`).
5. Tab **General Information**: catat `DISCORD_APPLICATION_ID` dan
   `DISCORD_PUBLIC_KEY`.
6. Tab **OAuth2 > URL Generator**: pilih scope `bot` + `applications.commands`,
   izin minimal (View Channel, Send Messages, Embed Links, Manage Events jika
   perlu sinkron Scheduled Events). Tautan yang dihasilkan di sinilah yang
   dibagikan untuk meng-install bot ke server lain.

### 2. Isi `.env`

```bash
cp .env.example .env
```

Isi semua nilai di `.env` sesuai hasil langkah 1. `DATABASE_URL` sudah
cocok dengan konfigurasi `postgres` di `docker-compose.yml`; cukup ganti
password default di kedua tempat (`DATABASE_URL` dan `POSTGRES_PASSWORD`)
secara konsisten.

`WEB_BASE_URL` harus **persis sama, karakter demi karakter**, dengan salah
satu redirect URI yang didaftarkan di Discord Developer Portal (Tab
**OAuth2 > Redirects**), termasuk skema (`https://`) dan tanpa trailing
slash — kalau tidak cocok, Discord menolak login dengan pesan "Invalid
OAuth2 redirect_uri". Dashboard ini sudah diarahkan lewat Cloudflare Tunnel
`urbana-tunneling` di server `192.168.1.222` (hostname
`wahanarekatekindo.co.id`) ke **`https://discord-event.wahanarekatekindo.co.id`**,
sudah diisi sebagai default di `.env.example`; pastikan URI yang sama persis
juga sudah ditambahkan di Discord Developer Portal.

Port host untuk service `web` di `docker-compose.yml` adalah **`8099`**
(bukan `8080` — port itu sudah dipakai container `sitkr-web` lain di server
yang sama), dibind ke `127.0.0.1` saja. Ingress rule tunnel-nya sudah diatur
ke `http://localhost:8099`; tidak ada langkah tambahan yang perlu Anda
lakukan di sisi `cloudflared`.

### 3. Jalankan

```bash
docker compose up --build
```

Ini menjalankan: `postgres` (database, tidak di-expose ke host),
`libretranslate` (mesin terjemahan self-hosted), `bot` (proses gateway +
scheduler), dan `web` (dashboard, port host `8099`). Migrasi database
diterapkan otomatis saat `bot`/`web` start.

> **Catatan hemat resource**: project ini menjalankan container PostgreSQL
> sendiri (bukan memakai instance PostgreSQL lain yang mungkin sudah ada di
> host) karena mengalihkannya membutuhkan akses `sudo` interaktif ke host
> untuk membuat role/database dan mengatur `pg_hba.conf` + `pgbouncer` (yang
> secara default hanya listen di `127.0.0.1`, tidak reachable dari
> container). Kalau ingin pindah ke instance host nanti, jalankan sendiri
> (ganti `<port>` dengan port instance PostgreSQL host, mis. hasil
> `pg_lsclusters`):
> ```bash
> sudo -u postgres psql -p <port> -c "CREATE ROLE event_bot LOGIN PASSWORD '<password>';"
> sudo -u postgres psql -p <port> -c "CREATE DATABASE event_bot OWNER event_bot;"
> ```
> lalu tambahkan baris `host event_bot event_bot 172.17.0.0/16 scram-sha-256`
> ke `pg_hba.conf` instance tersebut, reload servicenya, dan ubah
> `DATABASE_URL` di `.env` ke `postgres://event_bot:<password>@host.docker.internal:<port>/event_bot`
> serta tambahkan `extra_hosts: ["host.docker.internal:host-gateway"]` ke
> service `bot` dan `web` di `docker-compose.yml`, lalu hapus service
> `postgres` dan volume `postgres-data`.

## Pemakaian

### Slash command (di Discord)

- `/event-setup` — atur channel pengumuman, role mention, timezone, dan
  tingkatan reminder default. Butuh izin **Manage Server**.
- `/event-add` — buat event baru (judul, deskripsi, waktu mulai, recurrence
  opsional, maksimal peserta opsional). Mengirim embed pengumuman dengan
  tombol RSVP (Hadir/Mungkin/Tidak Hadir).
- `/event-list` — lihat event aktif beserta ID-nya.
- `/event-delete <id>` — batalkan event (butuh izin **Manage Server**).

### Dashboard web

Buka `WEB_BASE_URL` Anda → **Sign in with Discord**. Server yang tampil
adalah server tempat Anda punya izin Manage Server/Administrator **dan**
bot sudah terpasang di sana. Dari situ Anda bisa mengubah pengaturan server
dan membuat/membatalkan event tanpa mengetik slash command. Bahasa
antarmuka bisa diganti EN/ID lewat ikon bendera di pojok kanan atas,
tersimpan di cookie preferensi (bukan cookie sesi login).

### Fitur translator

Isi field "Bahasa terjemahan pengumuman" (di `/event-setup` atau dashboard)
dengan kode bahasa dipisah koma, misalnya `en,ja`. Judul dan deskripsi
setiap pengingat event akan diterjemahkan lewat LibreTranslate yang
berjalan di `docker-compose.yml`, hasilnya di-cache di database supaya
tidak diterjemahkan ulang.

## Keamanan yang Sudah Diterapkan

- **Isolasi multi-tenant**: setiap query database memfilter `guild_id`,
  mencegah data satu server terlihat/tertimpa oleh server lain.
- **Anti SQL injection**: seluruh akses database lewat `sqlx` dengan
  parameterized query (lihat `crates/db/src/queries.rs`), tidak ada
  interpolasi string ke SQL.
- **Anti penyalahgunaan mention**: setiap pesan yang dikirim bot memakai
  `allowed_mentions` kosong secara eksplisit, supaya judul/deskripsi event
  dari input pengguna tidak bisa dipakai untuk mem-parsing ping
  `@everyone`/`@here`/role.
- **Re-verifikasi otorisasi**: setiap aksi tulis di dashboard (ubah
  pengaturan, buat/batalkan event) mengecek ulang izin Manage
  Server/Administrator langsung ke Discord, bukan memakai cache dari saat
  login — pencabutan role admin berlaku seketika.
- **Cookie sesi aman**: `HttpOnly`, `SameSite=Lax` (mitigasi CSRF dasar),
  dan `Secure` di produksi (`COOKIE_SECURE=true`, default).
- **Prinsip least privilege**: bot hanya meminta Gateway Intent `GUILDS`,
  tidak membaca isi pesan member sama sekali.
- **Rahasia tidak masuk repo**: token/secret hanya lewat `.env`
  (sudah di-`.gitignore`); `.env.example` cuma berisi placeholder.
- **Database tidak ter-expose**: service `postgres` tidak punya port
  publikasi ke host, hanya bisa diakses dari network Docker internal.
- **Container non-root**: image runtime `bot`/`web` berjalan sebagai user
  tanpa privilese (`eventbot`), bukan root.

Pengerasan lanjutan yang masih bisa ditambahkan ke depannya: proteksi CSRF
berbasis token (saat ini mengandalkan `SameSite=Lax`), rate limiting pada
endpoint login/aksi tulis dashboard, dan audit log perubahan konfigurasi.
Lihat [SECURITY.md](SECURITY.md) untuk cara melaporkan kerentanan.

## Dokumentasi

| Dokumen | Isi |
|---|---|
| [CONTRIBUTING.md](CONTRIBUTING.md) | Cara berkontribusi: setup dev, konvensi commit, alur pull request. |
| [SECURITY.md](SECURITY.md) | Kebijakan keamanan dan cara melaporkan kerentanan. |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | Aturan perilaku komunitas kontributor. |
| [docs/arsitektur.md](docs/arsitektur.md) | Detail skema database, alur scheduler, dan alur OAuth2 dashboard. |
| [docs/deployment.md](docs/deployment.md) | Deployment Docker Compose dan pipeline CI/CD (self-hosted runner). |
| [docs/troubleshooting.md](docs/troubleshooting.md) | Masalah umum (rate limit Discord, redirect URI, dsb.) dan solusinya. |

## Struktur Proyek

```
discord-event-bot/
├── Cargo.toml                  # workspace
├── docker-compose.yml
├── Dockerfile                  # multi-stage build (bot + web)
├── .env.example
├── crates/
│   ├── db/                     # migrasi SQL, model, query bersama
│   ├── translate/               # trait Translator + LibreTranslateClient
│   ├── bot/                     # proses gateway serenity + poise + scheduler
│   └── web/                      # dashboard Axum (OAuth2, i18n, template)
├── docs/                        # dokumentasi tambahan
└── .github/workflows/           # CI (cargo check/test/fmt) + CD (self-hosted runner)
```

## CI/CD

- `ci.yml` — jalan di `ubuntu-latest` GitHub-hosted untuk setiap push/PR ke
  `main`: `cargo check`, `cargo test`, `cargo fmt --check`.
- `deploy.yml` — jalan di self-hosted runner yang terpasang langsung di
  server produksi (Wahana) setiap push ke `main`: sinkronisasi source
  (tanpa menyentuh `.env` maupun volume Docker yang sudah ada), build ulang
  image, `docker compose up -d`, lalu verifikasi semua container berjalan.

Detail lebih lanjut ada di [docs/deployment.md](docs/deployment.md).

## Catatan Pengembangan Lanjutan

- Kompilasi `sqlx` di proyek ini memakai query runtime (`query_as`/`query`,
  bukan macro `query!`), sehingga build Docker tidak butuh koneksi database
  saat `cargo build`.
- Logika recurring event masih sederhana (tambah hari/minggu/~30 hari),
  belum RFC5545 penuh — cukup untuk kebutuhan event berulang biasa.
- Dashboard dirender dengan string HTML polos (`crates/web/src/templates.rs`),
  bukan engine template seperti Askama, untuk menjaga jumlah dependency
  tetap kecil dan mudah diverifikasi.

## Berkontribusi

Kontribusi dipersilakan — lihat [CONTRIBUTING.md](CONTRIBUTING.md) untuk
cara setup environment dev, konvensi commit, dan alur pull request.

## Lisensi

[MIT](LICENSE) © 2026 Sapto Hadi.
