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

Direktori deploy persisten di server: `~/discord-event-bot/`. Direktori
ini menyimpan `.env` produksi yang sebenarnya (tidak pernah ikut di-sync
dari git) dan volume Docker bernama (`postgres-data`, model
LibreTranslate) yang tidak boleh hilang saat redeploy.

## CI/CD (GitHub Actions)

### `ci.yml` — GitHub-hosted runner

Jalan di `ubuntu-latest` pada setiap push/PR ke `main`:

```bash
cargo check --workspace --all-targets
cargo test --workspace
cargo fmt --all -- --check
```

Tidak menyentuh server produksi; hanya memverifikasi kode kompilasi, lulus
test, dan terformat konsisten.

### `deploy.yml` — self-hosted runner

Jalan di runner self-hosted yang terpasang langsung di server Wahana
(label `discord-event-bot`), dipicu setiap push ke `main`:

1. **Sync source** — `rsync -a --delete` dari checkout GitHub Actions ke
   `~/discord-event-bot/`, mengecualikan `.git`, `.env`, dan `.github`.
   `--delete` menghapus file yang sudah tidak ada di git, tapi **tidak
   pernah** menyentuh `.env` (dikecualikan secara eksplisit) atau volume
   Docker bernama (tidak termasuk file dalam checkout git sama sekali).
2. **Build images** — `docker compose build` di `~/discord-event-bot/`.
3. **Deploy** — `docker compose up -d`.
4. **Verify** — `docker compose ps`; job **gagal** (`exit 1`) kalau ada
   container berstatus `restarting`/`exited` setelah deploy, sekaligus
   mencetak `docker compose logs --tail 50` untuk debugging cepat lewat
   tab Actions di GitHub, tanpa perlu SSH manual.

Karena runner berjalan langsung di server produksi, pipeline ini **tidak
membutuhkan secret SSH** — runner sudah punya akses lokal ke Docker dan
ke direktori deploy.

### Memasang runner self-hosted baru

Kalau runner perlu dipasang ulang (mis. server baru atau runner lama
dicabut), ikuti langkah yang GitHub tampilkan di **Settings → Actions →
Runners → New self-hosted runner** pada repo ini, lalu jalankan
`sudo ./svc.sh install <user> && sudo ./svc.sh start` agar runner berjalan
sebagai systemd service dan otomatis start saat server reboot. Runner
self-hosted terikat ke repo/organisasi tempat ia didaftarkan — runner
yang didaftarkan ke organisasi lain tidak bisa dipakai ulang di sini.
