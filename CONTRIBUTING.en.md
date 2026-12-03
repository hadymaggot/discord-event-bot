[<img src="https://flagcdn.com/id.svg" width="18" alt="ID"> Indonesia](CONTRIBUTING.md) · **<img src="https://flagcdn.com/gb.svg" width="18" alt="EN"> English**

# Contributing

Contributions are welcome — from small bug fixes to new features. Changes
touching multiple components at once (bot, dashboard, database schema)
should ideally be split into several pull requests.

## Setting up a dev environment

Prerequisites: Docker + Docker Compose. A local Rust toolchain is **not
required** — the whole build and test suite can run via Docker.

```bash
git clone https://github.com/hadymaggot/discord-event-bot.git
cd discord-event-bot
cp .env.example .env
# fill in .env with at least your own Discord Application credentials
# (see "Setup Steps" in README.en.md)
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
runs on every push/PR to `main`.

## Project structure

| Path | Contents |
|---|---|
| `crates/db` | SQL migrations (`migrations/`), models, and shared parameterized `sqlx` queries. |
| `crates/translate` | `Translator` trait + `LibreTranslateClient` implementation. |
| `crates/bot` | Discord gateway process (`serenity`/`poise`): slash commands, RSVP button handler, background scheduler. |
| `crates/web` | Axum dashboard: routing, OAuth2, HTML templates (`templates.rs`), EN/ID i18n (`i18n.rs`). |
| `docs/` | Additional documentation (architecture, deployment, troubleshooting). |
| `.github/workflows/` | `ci.yml` (cargo check/test/fmt) and `deploy.yml` (deploy to the production server). |

## Making changes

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

## Commits and pull requests

1. Use [Conventional Commits](https://www.conventionalcommits.org/):
   `type(scope): description`, type one of `feat`, `fix`, `docs`,
   `refactor`, `test`, `ci`, `chore`. Breaking changes are marked with `!`
   after the type or `BREAKING CHANGE:` in the body.
2. One commit, one purpose; split large changes into several commits.
3. Make sure `cargo check`, `cargo test`, and `cargo fmt --all -- --check`
   pass before opening a PR (CI runs the same checks).
4. In the PR description, explain what changed and why, and any impact on
   the database schema/migrations if applicable.
