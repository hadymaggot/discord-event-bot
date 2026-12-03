**[<img src="https://flagcdn.com/id.svg" width="18" alt="ID"> Indonesia](#bahasa-indonesia)** · **[<img src="https://flagcdn.com/gb.svg" width="18" alt="EN"> English](#english)**

# Berkontribusi / Contributing

## <a id="bahasa-indonesia"></a><img src="https://flagcdn.com/id.svg" width="20" alt="ID"> Bahasa Indonesia

Kontribusi dipersilakan — mulai dari perbaikan bug kecil sampai fitur baru.
Perubahan yang menyentuh banyak komponen sekaligus (bot, dashboard, skema
database) sebaiknya dipecah jadi beberapa pull request bila memungkinkan.

### Menyiapkan environment dev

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
pada setiap push ke `main`.

### Struktur proyek

| Path | Isi |
|---|---|
| `crates/db` | Migrasi SQL (`migrations/`), model, dan query `sqlx` terparameterisasi yang dipakai bersama. |
| `crates/translate` | Trait `Translator` + implementasi `LibreTranslateClient`. |
| `crates/bot` | Proses gateway Discord (`serenity`/`poise`): slash command, handler tombol RSVP, scheduler background. |
| `crates/web` | Dashboard Axum: routing, OAuth2, template HTML (`templates.rs`), i18n EN/ID (`i18n.rs`). |
| `docs/` | Dokumen tambahan (arsitektur, deployment, troubleshooting). |
| `.github/workflows/` | `ci.yml` (self-hosted, push ke `main`) dan `deploy.yml` (fallback manual, `workflow_dispatch` saja -- deploy produksi lewat cron di server, lihat docs/deployment.md). |

### Menambahkan perubahan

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

### Commit dan pull request

1. Gunakan [Conventional Commits](https://www.conventionalcommits.org/):
   `tipe(lingkup): deskripsi`, tipe `feat`, `fix`, `docs`, `refactor`,
   `test`, `ci`, `chore`. Perubahan yang merusak kompatibilitas ditandai
   `!` setelah tipe atau `BREAKING CHANGE:` di body.
2. Satu commit satu maksud; pecah perubahan besar menjadi beberapa commit.
3. Pastikan `cargo check`, `cargo test`, dan `cargo fmt --all -- --check`
   lulus sebelum membuka PR (CI menjalankan hal yang sama).
4. Jelaskan di deskripsi PR: apa yang berubah dan mengapa, serta dampaknya
   ke skema database/migrasi bila ada.

## <a id="english"></a><img src="https://flagcdn.com/gb.svg" width="20" alt="EN"> English

Contributions are welcome — from small bug fixes to new features. Changes
touching multiple components at once (bot, dashboard, database schema)
should ideally be split into several pull requests.

### Setting up a dev environment

Prerequisites: Docker + Docker Compose. A local Rust toolchain is **not
required** — the whole build and test suite can run via Docker.

```bash
git clone https://github.com/hadymaggot/discord-event-bot.git
cd discord-event-bot
cp .env.example .env
# fill in .env with at least your own Discord Application credentials
# (see "Setup Steps" in README.md)
docker compose up --build
```

If you already have a local Rust toolchain installed (optional, for faster
iteration without rebuilding the Docker image every time):

```bash
cargo check --workspace --all-targets
cargo test --workspace
cargo fmt --all
```

These three commands are the same ones CI (`.github/workflows/ci.yml`)
runs on every push to `main`.

### Project structure

| Path | Contents |
|---|---|
| `crates/db` | SQL migrations (`migrations/`), models, and shared parameterized `sqlx` queries. |
| `crates/translate` | `Translator` trait + `LibreTranslateClient` implementation. |
| `crates/bot` | Discord gateway process (`serenity`/`poise`): slash commands, RSVP button handler, background scheduler. |
| `crates/web` | Axum dashboard: routing, OAuth2, HTML templates (`templates.rs`), EN/ID i18n (`i18n.rs`). |
| `docs/` | Additional documentation (architecture, deployment, troubleshooting). |
| `.github/workflows/` | `ci.yml` (self-hosted, on push to `main`) and `deploy.yml` (manual fallback, `workflow_dispatch` only -- production deploys run via cron on the server, see docs/deployment.md). |

### Making changes

- **Multi-tenant isolation must be preserved.** Any new query in
  `crates/db/src/queries.rs` that touches per-server data must filter by
  `guild_id`. See [SECURITY.md](SECURITY.md) for the vulnerability
  categories considered critical in this project.
- **Queries go through runtime `sqlx`** (`query`/`query_as`), not the
  `query!` macro, so `cargo build`/the Docker build never needs a database
  connection. Never interpolate any string into SQL.
- **New slash commands** are registered in
  `crates/bot/src/commands/mod.rs`, one file per command in the same
  folder, following the `event_setup.rs`/`event_add.rs` pattern.
- **New dashboard routes** are registered in `crates/web/src/routes.rs`;
  write actions (not `GET`) must re-verify Manage Server/Administrator
  permission via `verify_guild_access`, never relying on the login
  session's cache.
- **Dashboard UI text** goes through `crates/web/src/i18n.rs` to stay
  available in both EN and ID; don't hardcode single-language strings in
  `templates.rs`.

### Commits and pull requests

1. Use [Conventional Commits](https://www.conventionalcommits.org/):
   `type(scope): description`, type one of `feat`, `fix`, `docs`,
   `refactor`, `test`, `ci`, `chore`. Breaking changes are marked with `!`
   after the type or `BREAKING CHANGE:` in the body.
2. One commit, one purpose; split large changes into several commits.
3. Make sure `cargo check`, `cargo test`, and `cargo fmt --all -- --check`
   pass before opening a PR (CI runs the same checks).
4. In the PR description, explain what changed and why, and any impact on
   the database schema/migrations if applicable.
