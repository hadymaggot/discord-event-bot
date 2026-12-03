**[<img src="https://flagcdn.com/id.svg" width="18" alt="ID"> Indonesia](#bahasa-indonesia)** · **[<img src="https://flagcdn.com/gb.svg" width="18" alt="EN"> English](#english)**

# discord-event-bot

![License](https://img.shields.io/badge/License-MIT-blue?style=flat)
![Rust](https://img.shields.io/badge/Rust-stable-orange?style=flat&logo=rust&logoColor=white)
![Docker](https://img.shields.io/badge/Docker-Compose-2496ED?style=flat&logo=docker&logoColor=white)
[![CI](https://img.shields.io/github/actions/workflow/status/hadymaggot/discord-event-bot/ci.yml?branch=main&style=flat&label=CI)](https://github.com/hadymaggot/discord-event-bot/actions/workflows/ci.yml)
[![Sponsor on GitHub](https://img.shields.io/badge/Sponsor_on-GitHub-ea4aaa?style=flat&logo=githubsponsors&logoColor=white)](https://github.com/sponsors/hadymaggot)
[![Support on Saweria](https://img.shields.io/badge/Support_on-Saweria-faae2b?style=flat&logo=buymeacoffee&logoColor=white)](https://saweria.co/hadymaggot)

## <a id="bahasa-indonesia"></a><img src="https://flagcdn.com/id.svg" width="20" alt="ID"> Bahasa Indonesia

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

### Arsitektur

| Komponen | Isi |
|---|---|
| `crates/db` | Migrasi SQL, model, dan query SQL (parameterized) yang dipakai bersama oleh `bot` dan `web`. |
| `crates/translate` | Trait `Translator` + implementasi `LibreTranslateClient` (self-hosted, gratis selamanya). |
| `crates/bot` | Proses gateway Discord: slash command, tombol RSVP, dan scheduler background (reminder + event berulang). |
| `crates/web` | Dashboard Axum: login OAuth2 Discord, atur konfigurasi server, buat/batalkan event, EN/ID toggle. |

Database: PostgreSQL self-host, satu sumber data yang dibaca/ditulis oleh
`bot` maupun `web` — perubahan dari dashboard langsung dipakai scheduler,
tanpa perlu restart bot.

### Alur Proses Bisnis

```mermaid
flowchart TD
    A1["/event-setup atau dashboard: atur channel, role mention, timezone, reminder tiers"] --> A2[Konfigurasi guild tersimpan]
    A2 --> B1["/event-add atau dashboard: buat event baru"]
    B1 --> B2[Event + tingkatan reminder tersimpan ke database]
    B2 --> B3[Bot kirim embed pengumuman + tombol RSVP]
    B3 --> C1[Member klik Hadir / Mungkin / Tidak Hadir]
    C1 --> C2[event_rsvps di-upsert, embed pengumuman diperbarui]
    B2 --> D1[Scheduler loop setiap 30 detik]
    D1 --> D2{Ada reminder yang jatuh tempo?}
    D2 -- Tidak --> D1
    D2 -- Ya --> D3[Terjemahkan judul/deskripsi bila perlu, hasil di-cache]
    D3 --> D4[Kirim pesan reminder ke channel pengumuman]
    D4 --> D5{Tier reminder "mulai sekarang" & event berulang?}
    D5 -- Ya --> D6[Hitung occurrence berikutnya]
    D6 --> B2
    D5 -- Tidak --> D7[Tandai reminder sebagai terkirim]
    D7 --> D1
    B2 --> E1["/event-delete atau dashboard: batalkan event"]
    E1 --> E2[Status event jadi cancelled, reminder berikutnya dilewati]
```

### Mulai cepat

```bash
git clone https://github.com/hadymaggot/discord-event-bot.git
cd discord-event-bot
cp .env.example .env
# isi .env sesuai "Langkah Setup" di bawah
docker compose up --build
```

### Langkah Setup

#### 1. Buat Discord Application

1. Buka [Discord Developer Portal](https://discord.com/developers/applications) → **New Application**.
2. Tab **Bot**: klik **Reset Token** untuk mendapat `DISCORD_BOT_TOKEN`, lalu
   aktifkan **Public Bot** (supaya bisa di-invite ke server lain) dan,
   di bagian **Privileged Gateway Intents**, aktifkan **Message Content
   Intent** (dibutuhkan command **Translate** untuk membaca isi pesan orang
   lain -- tanpa ini Discord selalu mengosongkan `content`/`embeds` pesan
   yang bot fetch).
3. Tab **OAuth2 > General**: catat `DISCORD_CLIENT_ID` dan `DISCORD_CLIENT_SECRET`.
4. Tab **OAuth2 > Redirects**: tambahkan redirect URI dashboard, misalnya
   `https://<hostname-cloudflare-tunnel-anda>/callback` (sesuaikan dengan
   `WEB_BASE_URL` di `.env`).
5. Tab **General Information**: catat `DISCORD_APPLICATION_ID` dan
   `DISCORD_PUBLIC_KEY`.
6. Tab **OAuth2 > URL Generator**: pilih scope `bot` + `applications.commands`,
   izin minimal (View Channel, Send Messages, Embed Links, Read Message
   History -- dibutuhkan command **Translate**, Manage Events jika perlu
   sinkron Scheduled Events). Tautan yang dihasilkan di sinilah yang
   dibagikan untuk meng-install bot ke server lain.
7. Catat Discord user ID Anda sendiri (aktifkan Developer Mode di Discord
   lalu klik kanan nama Anda → **Copy User ID**) untuk diisi ke
   `OWNER_DISCORD_ID` di `.env` — akun inilah yang jadi pemilik/super admin
   dashboard.

#### 2. Isi `.env`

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

#### 3. Jalankan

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

### Pemakaian

#### Slash command (di Discord)

- `/event-setup` — atur channel pengumuman, role mention, timezone, dan
  tingkatan reminder default. Butuh izin **Manage Server**.
- `/event-add` — buat event baru (judul, deskripsi, waktu mulai, recurrence
  opsional, maksimal peserta opsional). Mengirim embed pengumuman dengan
  tombol RSVP (Hadir/Mungkin/Tidak Hadir).
- `/event-list` — lihat event aktif beserta ID-nya.
- `/event-delete <id>` — batalkan event (butuh izin **Manage Server**).

#### Dashboard web

Buka `WEB_BASE_URL` Anda. Halaman login mengutamakan **passkey** (WebAuthn) —
kalau perangkat Anda belum punya passkey terdaftar, tombol "Minta akses lewat
Discord" baru muncul setelah login passkey gagal/dibatalkan. Login lewat
Discord hanya berfungsi sebagai jalur permintaan akses: akun yang Discord
user ID-nya cocok dengan `OWNER_DISCORD_ID` di `.env` otomatis jadi pemilik
(super admin) dan langsung disetujui; akun lain masuk status "menunggu
persetujuan" sampai pemilik menyetujuinya lewat `/admin/approvals` (pemilik
mendapat notifikasi DM dari bot saat ada permintaan baru, dan pemohon
mendapat DM saat disetujui — status disetujui/dicabut berlaku seketika,
tanpa perlu login ulang). Setelah disetujui, admin bisa mendaftarkan
passkey-nya sendiri di `/passkey/setup` supaya login berikutnya tidak perlu
lewat Discord lagi (passkey tidak bisa "diberikan" dari sisi server — murni
kredensial di perangkat masing-masing).

Server yang tampil di dashboard adalah server tempat Anda punya izin Manage
Server/Administrator **dan** bot sudah terpasang di sana. Dari situ Anda
bisa mengubah pengaturan server dan membuat/membatalkan event tanpa
mengetik slash command. Bahasa antarmuka bisa diganti EN/ID lewat ikon
bendera di pojok kanan atas, tersimpan di cookie preferensi (bukan cookie
sesi login).

#### Diagram Alur Akses & Persetujuan

```mermaid
flowchart TD
    A[Buka dashboard] --> B{Punya passkey terdaftar?}
    B -- Ya --> C[Login dengan passkey]
    C --> D[Sesi dashboard aktif]
    B -- Tidak / gagal --> E[Login lewat Discord OAuth2]
    E --> F{Discord user ID == OWNER_DISCORD_ID?}
    F -- Ya --> G[Auto-approved sebagai owner/super admin]
    G --> D
    F -- Tidak --> H[Status: menunggu persetujuan]
    H --> I[Owner menerima DM notifikasi]
    I --> J[Owner review di /admin/approvals]
    J -- Disetujui --> K[Pemohon menerima DM]
    K --> L[Daftarkan passkey sendiri di /passkey/setup]
    L --> D
    J -- Ditolak / dicabut --> H
    D --> M{Setiap aksi tulis}
    M --> N[Re-verifikasi izin Manage Server/Administrator ke Discord]
    N -- Lolos --> O[Aksi dijalankan]
    N -- Gagal / dicabut --> P[Akses ditolak + sesi logout]
```

#### Fitur translator

Isi field "Bahasa terjemahan pengumuman" (di `/event-setup` atau dashboard)
dengan kode bahasa dipisah koma, misalnya `en,ja`. Judul dan deskripsi
setiap pengingat event akan diterjemahkan lewat LibreTranslate yang
berjalan di `docker-compose.yml`, hasilnya di-cache di database supaya
tidak diterjemahkan ulang.

### Keamanan yang Sudah Diterapkan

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
- **Gerbang persetujuan admin**: akun dashboard tidak bisa melihat atau
  mengelola apa pun sampai pemilik (`OWNER_DISCORD_ID`) menyetujuinya lewat
  `/admin/approvals`; status persetujuan dicek ulang di setiap request
  (tidak di-cache di sesi), jadi pencabutan akses berlaku seketika dan juga
  memaksa logout sesi aktif admin tersebut.
- **Passkey terikat ke perangkat**: passkey hanya bisa didaftarkan oleh
  admin yang sudah disetujui untuk akunnya sendiri, tidak bisa diberikan
  dari jarak jauh oleh siapa pun.
- **Cookie sesi aman**: `HttpOnly`, `SameSite=Lax` (mitigasi CSRF dasar),
  dan `Secure` di produksi (`COOKIE_SECURE=true`, default).
- **Prinsip least privilege**: bot hanya meminta Gateway Intent `GUILDS` +
  `MESSAGE_CONTENT` (yang terakhir khusus untuk command **Translate**, dan
  cuma berlaku saat member sendiri yang memicunya lewat klik kanan pesan --
  bot tidak pernah membaca histori pesan secara pasif di latar belakang).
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

### Dokumentasi

| Dokumen | Isi |
|---|---|
| [CONTRIBUTING.md](CONTRIBUTING.md) | Cara berkontribusi: setup dev, konvensi commit, alur pull request. |
| [SECURITY.md](SECURITY.md) | Kebijakan keamanan dan cara melaporkan kerentanan. |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | Aturan perilaku komunitas kontributor. |
| [docs/arsitektur.md](docs/arsitektur.md) | Detail skema database, alur scheduler, dan alur OAuth2 dashboard. |
| [docs/deployment.md](docs/deployment.md) | Deployment Docker Compose dan pipeline CI/CD (self-hosted runner). |
| [docs/troubleshooting.md](docs/troubleshooting.md) | Masalah umum (rate limit Discord, redirect URI, dsb.) dan solusinya. |

### Struktur Proyek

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
└── .github/workflows/           # CI + CD, keduanya di runner self-hosted
```

### CI/CD

- `ci.yml` — `cargo check`, `cargo test`, `cargo fmt --check`, jalan di
  runner self-hosted (bukan GitHub-hosted) hanya saat push ke `main`.
- **Deploy produksi tidak lagi lewat GitHub Actions.** Server Wahana
  menjalankan `~/discord-event-bot-autodeploy.sh` lewat cron setiap 5 menit:
  cek commit baru di `origin/main`, kalau ada langsung `git reset --hard`,
  `docker compose build`, `docker compose up -d`, lalu verifikasi semua
  container sehat (log di `~/discord-event-bot-deploy.log` di server). Ini
  sengaja dipisah dari GitHub Actions supaya deploy tetap jalan meskipun
  akses Actions ke akun ini sewaktu-waktu terganggu.
- `deploy.yml` masih ada sebagai jalur manual (`workflow_dispatch` saja,
  tanpa trigger `push`) untuk kasus yang perlu deploy dipicu langsung dari
  GitHub — tidak dijalankan otomatis lagi, supaya tidak balapan dengan cron
  di atas.

Detail lebih lanjut ada di [docs/deployment.md](docs/deployment.md).

### Catatan Pengembangan Lanjutan

- Kompilasi `sqlx` di proyek ini memakai query runtime (`query_as`/`query`,
  bukan macro `query!`), sehingga build Docker tidak butuh koneksi database
  saat `cargo build`.
- Logika recurring event masih sederhana (tambah hari/minggu/~30 hari),
  belum RFC5545 penuh — cukup untuk kebutuhan event berulang biasa.
- Dashboard dirender dengan string HTML polos (`crates/web/src/templates.rs`),
  bukan engine template seperti Askama, untuk menjaga jumlah dependency
  tetap kecil dan mudah diverifikasi.

### Berkontribusi

Kontribusi dipersilakan — lihat [CONTRIBUTING.md](CONTRIBUTING.md) untuk
cara setup environment dev, konvensi commit, dan alur pull request.

### Lisensi

[MIT](LICENSE) © 2026 Sapto Hadi.

## <a id="english"></a><img src="https://flagcdn.com/gb.svg" width="20" alt="EN"> English

A dynamic multi-server Discord event-notification bot written in Rust
(`serenity` + `poise`), with a web dashboard (Axum) for managing events and
server configuration without typing slash commands. Everything runs via
Docker Compose — no local Rust toolchain required.

- Button-based RSVP (Attending/Maybe/Not Attending), multi-tier reminders,
  and simple recurring events.
- Web dashboard with Discord OAuth2 login, live re-verification of
  permissions on every write action, and an EN/ID language toggle.
- Event-announcement translation, self-hosted via LibreTranslate (free
  forever, no API key).
- Full multi-tenant isolation: one PostgreSQL database shared by every
  Discord server that installs the bot, filtered by `guild_id` on every
  query.

### Architecture

| Component | Contents |
|---|---|
| `crates/db` | SQL migrations, models, and parameterized queries shared by `bot` and `web`. |
| `crates/translate` | `Translator` trait + `LibreTranslateClient` implementation (self-hosted, free forever). |
| `crates/bot` | Discord gateway process: slash commands, RSVP buttons, and the background scheduler (reminders + recurring events). |
| `crates/web` | Axum dashboard: Discord OAuth2 login, server configuration, event create/cancel, EN/ID toggle. |

Database: self-hosted PostgreSQL, a single source of data read and written
by both `bot` and `web` — changes made from the dashboard are picked up by
the scheduler immediately, with no bot restart required.

### Business Process Flow

```mermaid
flowchart TD
    A1["/event-setup or dashboard: set channel, mention role, timezone, reminder tiers"] --> A2[Guild configuration saved]
    A2 --> B1["/event-add or dashboard: create a new event"]
    B1 --> B2[Event + reminder tiers saved to the database]
    B2 --> B3[Bot posts an announcement embed with RSVP buttons]
    B3 --> C1[Member clicks Attending / Maybe / Not Attending]
    C1 --> C2[event_rsvps upserted, announcement embed updated]
    B2 --> D1[Scheduler loop every 30 seconds]
    D1 --> D2{Any reminder due?}
    D2 -- No --> D1
    D2 -- Yes --> D3[Translate title/description if needed, cache the result]
    D3 --> D4[Send the reminder message to the announcement channel]
    D4 --> D5{Reminder tier is "right now" & event recurring?}
    D5 -- Yes --> D6[Compute the next occurrence]
    D6 --> B2
    D5 -- No --> D7[Mark reminder as sent]
    D7 --> D1
    B2 --> E1["/event-delete or dashboard: cancel the event"]
    E1 --> E2[Event status becomes cancelled, future reminders skipped]
```

### Quick start

```bash
git clone https://github.com/hadymaggot/discord-event-bot.git
cd discord-event-bot
cp .env.example .env
# fill in .env according to "Setup Steps" below
docker compose up --build
```

### Setup Steps

#### 1. Create a Discord Application

1. Open the [Discord Developer Portal](https://discord.com/developers/applications) → **New Application**.
2. **Bot** tab: click **Reset Token** to get `DISCORD_BOT_TOKEN`, then
   enable **Public Bot** (so it can be invited to other servers) and, under
   **Privileged Gateway Intents**, enable **Message Content Intent** (needed
   by the **Translate** command to read other members' message content --
   without it Discord always blanks out the `content`/`embeds` of any
   message the bot fetches).
3. **OAuth2 > General** tab: note `DISCORD_CLIENT_ID` and `DISCORD_CLIENT_SECRET`.
4. **OAuth2 > Redirects** tab: add the dashboard's redirect URI, e.g.
   `https://<your-cloudflare-tunnel-hostname>/callback` (must match
   `WEB_BASE_URL` in `.env`).
5. **General Information** tab: note `DISCORD_APPLICATION_ID` and
   `DISCORD_PUBLIC_KEY`.
6. **OAuth2 > URL Generator** tab: select scopes `bot` + `applications.commands`,
   with minimal permissions (View Channel, Send Messages, Embed Links, Read
   Message History -- required by the **Translate** command, Manage Events
   if Scheduled Events sync is needed). The resulting link is what you share
   to install the bot on other servers.
7. Note your own Discord user ID (enable Developer Mode in Discord, then
   right-click your name → **Copy User ID**) to fill in `OWNER_DISCORD_ID`
   in `.env` -- this account becomes the dashboard's owner/super admin.

#### 2. Fill in `.env`

```bash
cp .env.example .env
```

Fill in every value in `.env` based on step 1. `DATABASE_URL` already
matches the `postgres` service in `docker-compose.yml`; just change the
default password consistently in both places (`DATABASE_URL` and
`POSTGRES_PASSWORD`).

`WEB_BASE_URL` must match **character for character** one of the redirect
URIs registered in the Discord Developer Portal (**OAuth2 > Redirects**
tab), including the scheme (`https://`) and with no trailing slash —
otherwise Discord rejects the login with "Invalid OAuth2 redirect_uri". This
dashboard is already routed through the `urbana-tunneling` Cloudflare Tunnel
on server `192.168.1.222` (hostname `wahanarekatekindo.co.id`) to
**`https://discord-event.wahanarekatekindo.co.id`**, already set as the
default in `.env.example`; make sure the exact same URI is also added in the
Discord Developer Portal.

The host port for the `web` service in `docker-compose.yml` is **`8099`**
(not `8080` — that port is already used by another `sitkr-web` container on
the same server), bound to `127.0.0.1` only. The tunnel's ingress rule is
already set to `http://localhost:8099`; no extra steps are needed on the
`cloudflared` side.

#### 3. Run it

```bash
docker compose up --build
```

This starts: `postgres` (database, not exposed to the host),
`libretranslate` (self-hosted translation engine), `bot` (gateway process +
scheduler), and `web` (dashboard, host port `8099`). Database migrations
are applied automatically when `bot`/`web` start.

> **Resource-saving note**: this project runs its own PostgreSQL container
> (rather than using another PostgreSQL instance that might already exist
> on the host) because switching to one requires interactive `sudo` access
> on the host to create a role/database and configure `pg_hba.conf` +
> `pgbouncer` (which by default only listens on `127.0.0.1`, unreachable
> from a container). To switch to a host instance later, run this yourself
> (replace `<port>` with the host PostgreSQL instance's port, e.g. from
> `pg_lsclusters`):
> ```bash
> sudo -u postgres psql -p <port> -c "CREATE ROLE event_bot LOGIN PASSWORD '<password>';"
> sudo -u postgres psql -p <port> -c "CREATE DATABASE event_bot OWNER event_bot;"
> ```
> then add the line `host event_bot event_bot 172.17.0.0/16 scram-sha-256`
> to that instance's `pg_hba.conf`, reload the service, change
> `DATABASE_URL` in `.env` to
> `postgres://event_bot:<password>@host.docker.internal:<port>/event_bot`,
> add `extra_hosts: ["host.docker.internal:host-gateway"]` to the `bot` and
> `web` services in `docker-compose.yml`, and remove the `postgres` service
> and `postgres-data` volume.

### Usage

#### Slash commands (in Discord)

- `/event-setup` — set the announcement channel, mention role, timezone,
  and default reminder tiers. Requires **Manage Server**.
- `/event-add` — create a new event (title, description, start time,
  optional recurrence, optional max participants). Sends an announcement
  embed with RSVP buttons (Attending/Maybe/Not Attending).
- `/event-list` — list active events with their IDs.
- `/event-delete <id>` — cancel an event (requires **Manage Server**).

#### Web dashboard

Open your `WEB_BASE_URL`. The login page leads with **passkey** (WebAuthn)
sign-in -- the "Request access with Discord" button only appears after a
passkey sign-in fails or is cancelled (e.g. no passkey registered on that
device yet). Signing in with Discord is only the access-request path: the
account whose Discord user ID matches `OWNER_DISCORD_ID` in `.env` becomes
the owner/super admin automatically and is auto-approved; every other
account lands in a "pending approval" state until the owner approves it at
`/admin/approvals` (the owner gets a DM from the bot on each new request,
and the requester gets a DM once approved -- approvals and revocations take
effect immediately, no re-login needed). Once approved, an admin can
register their own passkey at `/passkey/setup` so future sign-ins skip
Discord entirely (a passkey can't be granted remotely -- it's a credential
tied to that person's own device).

The servers shown on the dashboard are the ones where you have Manage
Server/Administrator permission **and** the bot is already installed. From
there you can change server settings and create/cancel events without
typing slash commands. The interface language can be switched EN/ID via the
flag icons in the top-right corner, stored in a preference cookie (not the
login session cookie).

#### Translator feature

Fill in the "Announcement translation languages" field (in `/event-setup`
or the dashboard) with comma-separated language codes, e.g. `en,ja`. Each
event reminder's title and description are translated via the
LibreTranslate instance running in `docker-compose.yml`, with results
cached in the database to avoid re-translating.

### Security Measures Already in Place

- **Multi-tenant isolation**: every database query filters by `guild_id`,
  preventing one server's data from being seen or overwritten by another.
- **SQL injection protection**: all database access goes through `sqlx`
  with parameterized queries (see `crates/db/src/queries.rs`), no string
  interpolation into SQL.
- **Mention-abuse protection**: every message the bot sends explicitly uses
  an empty `allowed_mentions`, so event titles/descriptions from user input
  can't be used to trigger `@everyone`/`@here`/role pings.
- **Authorization re-verification**: every write action on the dashboard
  (changing settings, creating/cancelling events) re-checks Manage
  Server/Administrator permission directly against Discord, rather than
  relying on a cache from login time — revoking an admin role takes effect
  immediately.
- **Admin approval gate**: no dashboard account can view or manage anything
  until the owner (`OWNER_DISCORD_ID`) explicitly approves it at
  `/admin/approvals`; approval status is re-checked on every request (not
  cached in the session), so a revocation ends access immediately and also
  force-logs-out any of that admin's active sessions.
- **Passkeys are device-bound credentials**: a passkey can only be
  registered by an already-approved admin for their own account, never
  granted remotely by anyone else.
- **Secure session cookies**: `HttpOnly`, `SameSite=Lax` (basic CSRF
  mitigation), and `Secure` in production (`COOKIE_SECURE=true`, default).
- **Least privilege**: the bot only requests the `GUILDS` + `MESSAGE_CONTENT`
  Gateway Intents (the latter solely for the **Translate** command, and only
  ever on a message a member themselves right-clicks -- the bot never reads
  message history passively in the background).
- **No secrets in the repo**: tokens/secrets only go through `.env`
  (already `.gitignore`d); `.env.example` only has placeholders.
- **Database not exposed**: the `postgres` service has no port published to
  the host, reachable only from the internal Docker network.
- **Non-root containers**: the `bot`/`web` runtime images run as an
  unprivileged user (`eventbot`), not root.

Further hardening that could still be added: token-based CSRF protection
(currently relying on `SameSite=Lax`), rate limiting on the dashboard's
login/write endpoints, and a configuration-change audit log. See
[SECURITY.md](SECURITY.md) for how to report a vulnerability.

### Documentation

| Document | Contents |
|---|---|
| [CONTRIBUTING.md](CONTRIBUTING.md) | How to contribute: dev setup, commit conventions, pull request flow. |
| [SECURITY.md](SECURITY.md) | Security policy and how to report a vulnerability. |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | Contributor community conduct rules. |
| [docs/arsitektur.md](docs/arsitektur.md) | Database schema, scheduler flow, and dashboard OAuth2 flow details. |
| [docs/deployment.md](docs/deployment.md) | Docker Compose deployment and the CI/CD pipeline (self-hosted runner). |
| [docs/troubleshooting.md](docs/troubleshooting.md) | Common issues (Discord rate limits, redirect URI, etc.) and fixes. |

### Project Structure

```
discord-event-bot/
├── Cargo.toml                  # workspace
├── docker-compose.yml
├── Dockerfile                  # multi-stage build (bot + web)
├── .env.example
├── crates/
│   ├── db/                     # shared SQL migrations, models, queries
│   ├── translate/               # Translator trait + LibreTranslateClient
│   ├── bot/                     # serenity + poise gateway process + scheduler
│   └── web/                      # Axum dashboard (OAuth2, i18n, templates)
├── docs/                        # additional documentation
└── .github/workflows/           # CI + CD, both on the self-hosted runner
```

### CI/CD

- `ci.yml` — `cargo check`, `cargo test`, `cargo fmt --check`, running on
  the self-hosted runner (not GitHub-hosted) only on push to `main`.
- **Production deploys no longer go through GitHub Actions.** The Wahana
  server runs `~/discord-event-bot-autodeploy.sh` via cron every 5 minutes:
  it checks `origin/main` for new commits and, if any are found, runs
  `git reset --hard`, `docker compose build`, `docker compose up -d`, then
  verifies every container is healthy (logged to
  `~/discord-event-bot-deploy.log` on the server). This is deliberately
  decoupled from GitHub Actions so deploys keep working even if Actions
  access for this account is ever disrupted.
- `deploy.yml` still exists as a manual fallback (`workflow_dispatch` only,
  no `push` trigger) for cases that need a deploy triggered directly from
  GitHub — it no longer runs automatically, to avoid racing with the cron
  job above.

See [docs/deployment.md](docs/deployment.md) for details.

### Further Development Notes

- `sqlx` in this project uses runtime queries (`query_as`/`query`, not the
  `query!` macro), so the Docker build never needs a database connection
  during `cargo build`.
- Recurring-event logic is still simple (add days/weeks/~30 days), not full
  RFC5545 — sufficient for ordinary recurring-event needs.
- The dashboard is rendered with plain HTML strings
  (`crates/web/src/templates.rs`), not a template engine like Askama, to
  keep the dependency count small and easy to audit.

### Contributing

Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md) for dev
environment setup, commit conventions, and the pull request flow.

### License

[MIT](LICENSE) © 2026 Sapto Hadi.
