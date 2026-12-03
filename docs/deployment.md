# Deployment

## Docker Compose

`docker-compose.yml` mendefinisikan 4 service:

| Service | Peran | Expose ke host |
|---|---|---|
| `postgres` | Database, satu sumber data untuk `bot` dan `web` | Tidak |
| `libretranslate` | Mesin terjemahan self-hosted | Tidak |
| `bot` | Proses gateway Discord + scheduler background | Tidak |
| `web` | Dashboard Axum | `127.0.0.1:8099` → `8080` di container |

`Dockerfile` memakai multi-stage build: stage `builder` (`rust:1-slim`)
mengompilasi workspace, stage runtime (`debian:bookworm-slim`) hanya
menyalin 2 binary hasil build (`bot`, `web`) dan menjalankannya sebagai
user non-root (`eventbot`).

```bash
docker compose up --build       # build + jalankan semua service
docker compose up -d --build    # sama, tapi di background
docker compose logs -f bot      # lihat log bot
docker compose logs -f web      # lihat log dashboard
```

## Deployment produksi (server Wahana)

Dashboard produksi berjalan di server `192.168.1.222`
(`wahanarekatekindo.co.id`), diekspos lewat Cloudflare Tunnel
`urbana-tunneling` yang sudah ada di server tersebut, dengan ingress rule
mengarah ke `http://localhost:8099` — persis port host service `web`.
Tidak ada konfigurasi tambahan di sisi `cloudflared` yang perlu dilakukan
untuk deploy ulang; cukup pastikan port `8099` di `docker-compose.yml`
tidak berubah.

Direktori deploy persisten di server: `~/discord-event-bot/`. Sejak
2026-12-03 direktori ini adalah **git clone asli** dari repo ini di branch
`main` (sebelumnya hasil `rsync` dari checkout GitHub Actions tanpa
`.git`). Direktori ini menyimpan `.env` produksi yang sebenarnya (tidak
pernah tersentuh `git reset --hard` karena tidak di-track git — lihat
`.gitignore`) dan volume Docker bernama (`discord-event-bot_postgres-data`,
`discord-event-bot_libretranslate-models`) yang tidak boleh hilang saat
redeploy. Nama volume ini diturunkan dari basename direktori
(`discord-event-bot`), jadi jangan pernah mengganti nama direktori ini
tanpa migrasi volume manual.

## Deploy produksi: cron, bukan GitHub Actions

Akun GitHub yang dipakai untuk repo ini sedang billing-locked, yang
memblokir runner **GitHub-hosted** (`ubuntu-latest`) tapi tidak memblokir
runner **self-hosted**. Supaya deploy produksi tidak bergantung sama
sekali pada ketersediaan GitHub Actions untuk akun ini, mekanisme deploy
utama dipindah ke cron langsung di server Wahana:

- **Script**: `~/discord-event-bot-autodeploy.sh` (di luar direktori repo,
  supaya tidak ikut ter-reset oleh `git reset --hard` yang dijalankannya
  sendiri).
- **Cron**: `*/5 * * * * /home/saptohadi/discord-event-bot-autodeploy.sh`
  (lihat `crontab -l` di server).
- **Logika**: `git fetch origin main` lalu bandingkan `HEAD` lokal dengan
  `origin/main`. Kalau sama, keluar tanpa melakukan apa pun (no-op, cepat).
  Kalau beda: `git reset --hard origin/main` (tidak pernah `git clean`,
  supaya `.env` yang untracked tidak ikut terhapus), `docker compose
  build`, `docker compose up -d`, lalu verifikasi tidak ada container
  berstatus `restarting`/`exited`.
- **Lock**: `flock -n` pada `/tmp/discord-event-bot-deploy.lock` mencegah
  dua proses deploy jalan bersamaan kalau build sebelumnya belum selesai
  dalam 5 menit.
- **Log**: `~/discord-event-bot-deploy.log` di server (dipangkas otomatis
  ke 2000 baris terakhir supaya tidak membengkak tanpa batas).

Script ini sengaja terpisah dari sistem `autopull.sh`/`autobuild.sh`
generik yang sudah ada di crontab server (dipakai proyek lain di bawah
`/www/wwwroot`) karena skrip generik itu memakai `git clean -fd`, yang
akan ikut menghapus `.env` di direktori ini.

## CI/CD (GitHub Actions)

### `ci.yml` — self-hosted runner

Jalan di runner self-hosted (label `discord-event-bot`), **hanya** saat
push ke `main` (bukan `pull_request`, karena merge ke `main` sudah
dibatasi ke commit milik pemilik repo lewat worker auto-merge — jalankan
job yang dipicu `pull_request` di runner ini tidak aman):

```bash
cargo check --workspace --all-targets
cargo test --workspace
cargo fmt --all -- --check
```

Tidak menyentuh server produksi; hanya memverifikasi kode kompilasi, lulus
test, dan terformat konsisten.

### `deploy.yml` — fallback manual (`workflow_dispatch` saja)

Sejak deploy utama dipindah ke cron di atas, workflow ini **tidak lagi
jalan otomatis saat push** — trigger `push` sengaja dihapus supaya tidak
balapan dengan cron job yang menyentuh direktori `~/discord-event-bot`
yang sama. Workflow ini masih bisa dipicu manual (tab **Actions** → pilih
`Deploy` → **Run workflow**) untuk kasus yang perlu deploy dipicu langsung
dari GitHub; langkah-langkahnya (`rsync` source, `docker compose build`,
`docker compose up -d`, verifikasi) tidak berubah.

### Memasang runner self-hosted baru

Kalau runner perlu dipasang ulang (mis. server baru atau runner lama
dicabut), ikuti langkah yang GitHub tampilkan di **Settings → Actions →
Runners → New self-hosted runner** pada repo ini, lalu jalankan
`sudo ./svc.sh install <user> && sudo ./svc.sh start` agar runner berjalan
sebagai systemd service dan otomatis start saat server reboot. Runner
self-hosted terikat ke repo/organisasi tempat ia didaftarkan — runner
yang didaftarkan ke organisasi lain tidak bisa dipakai ulang di sini.
