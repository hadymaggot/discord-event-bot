**<img src="https://flagcdn.com/id.svg" width="18" alt="ID"> Indonesia** · [<img src="https://flagcdn.com/gb.svg" width="18" alt="EN"> English](CONTRIBUTING.en.md)

# Berkontribusi

Kontribusi dipersilakan — mulai dari perbaikan bug kecil sampai fitur baru.
Perubahan yang menyentuh banyak komponen sekaligus (bot, dashboard, skema
database) sebaiknya dipecah jadi beberapa pull request bila memungkinkan.

## Menyiapkan environment dev

Prasyarat: Docker + Docker Compose. Rust toolchain lokal **tidak wajib** —
seluruh build dan test bisa dijalankan lewat Docker.

```bash
git clone https://github.com/hadymaggot/discord-event-bot.git
cd discord-event-bot
cp .env.example .env
# isi .env minimal dengan kredensial Discord Application Anda sendiri
# (lihat "Langkah Setup" di README.md)
docker compose up --build
```

Kalau Anda sudah memasang Rust toolchain secara lokal (opsional, untuk
iterasi lebih cepat tanpa rebuild image Docker setiap kali):

```bash
cargo check --workspace --all-targets
cargo test --workspace
cargo fmt --all
```

Ketiga perintah di atas adalah yang juga dijalankan CI (`.github/workflows/ci.yml`)
pada setiap push/PR ke `main`.

## Struktur proyek

| Path | Isi |
|---|---|
| `crates/db` | Migrasi SQL (`migrations/`), model, dan query `sqlx` terparameterisasi yang dipakai bersama. |
| `crates/translate` | Trait `Translator` + implementasi `LibreTranslateClient`. |
| `crates/bot` | Proses gateway Discord (`serenity`/`poise`): slash command, handler tombol RSVP, scheduler background. |
| `crates/web` | Dashboard Axum: routing, OAuth2, template HTML (`templates.rs`), i18n EN/ID (`i18n.rs`). |
| `docs/` | Dokumen tambahan (arsitektur, deployment, troubleshooting). |
| `.github/workflows/` | `ci.yml` (cargo check/test/fmt) dan `deploy.yml` (deploy ke server produksi). |

## Menambahkan perubahan

- **Isolasi multi-tenant wajib dijaga.** Setiap query baru di
  `crates/db/src/queries.rs` yang menyentuh data per-server harus
  memfilter `guild_id`. Lihat [SECURITY.md](SECURITY.md) untuk kategori
  kerentanan yang dianggap kritis di project ini.
- **Query lewat `sqlx` runtime** (`query`/`query_as`), bukan macro `query!`,
  supaya `cargo build`/Docker build tidak butuh koneksi database. Jangan
  interpolasi string apa pun ke SQL.
- **Slash command baru** didaftarkan di `crates/bot/src/commands/mod.rs`,
  satu file per command di folder yang sama, mengikuti pola
  `event_setup.rs`/`event_add.rs`.
- **Route dashboard baru** didaftarkan di `crates/web/src/routes.rs`; aksi
  tulis (bukan `GET`) wajib re-verifikasi izin Manage
  Server/Administrator lewat `verify_guild_access`, tidak boleh
  mengandalkan cache sesi login.
- **Teks antarmuka** dashboard melalui `crates/web/src/i18n.rs` supaya
  tetap tersedia dalam EN dan ID; jangan hardcode string bahasa tunggal di
  `templates.rs`.

## Commit dan pull request

1. Gunakan [Conventional Commits](https://www.conventionalcommits.org/):
   `tipe(lingkup): deskripsi`, tipe `feat`, `fix`, `docs`, `refactor`,
   `test`, `ci`, `chore`. Perubahan yang merusak kompatibilitas ditandai
   `!` setelah tipe atau `BREAKING CHANGE:` di body.
2. Satu commit satu maksud; pecah perubahan besar menjadi beberapa commit.
3. Pastikan `cargo check`, `cargo test`, dan `cargo fmt --all -- --check`
   lulus sebelum membuka PR (CI menjalankan hal yang sama).
4. Jelaskan di deskripsi PR: apa yang berubah dan mengapa, serta dampaknya
   ke skema database/migrasi bila ada.
