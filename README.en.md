[<img src="https://flagcdn.com/id.svg" width="18" alt="ID"> Indonesia](README.md) · **<img src="https://flagcdn.com/gb.svg" width="18" alt="EN"> English**

# Discord Event Bot (Rust) + Web Dashboard

![License](https://img.shields.io/badge/License-MIT-blue?style=flat)
![Rust](https://img.shields.io/badge/Rust-stable-orange?style=flat&logo=rust&logoColor=white)
![Docker](https://img.shields.io/badge/Docker-Compose-2496ED?style=flat&logo=docker&logoColor=white)
[![CI](https://img.shields.io/github/actions/workflow/status/hadymaggot/discord-event-bot/ci.yml?branch=main&style=flat&label=CI)](https://github.com/hadymaggot/discord-event-bot/actions/workflows/ci.yml)
[![Deploy](https://img.shields.io/github/actions/workflow/status/hadymaggot/discord-event-bot/deploy.yml?branch=main&style=flat&label=Deploy)](https://github.com/hadymaggot/discord-event-bot/actions/workflows/deploy.yml)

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

## Architecture

| Component | Contents |
|---|---|
| `crates/db` | SQL migrations, models, and parameterized queries shared by `bot` and `web`. |
| `crates/translate` | `Translator` trait + `LibreTranslateClient` implementation (self-hosted, free forever). |
| `crates/bot` | Discord gateway process: slash commands, RSVP buttons, and the background scheduler (reminders + recurring events). |
| `crates/web` | Axum dashboard: Discord OAuth2 login, server configuration, event create/cancel, EN/ID toggle. |

Database: self-hosted PostgreSQL, a single source of data read and written
by both `bot` and `web` — changes made from the dashboard are picked up by
the scheduler immediately, with no bot restart required.

## Quick start

```bash
git clone https://github.com/hadymaggot/discord-event-bot.git
cd discord-event-bot
cp .env.example .env
# fill in .env according to "Setup Steps" below
docker compose up --build
```

## Setup Steps

### 1. Create a Discord Application

1. Open the [Discord Developer Portal](https://discord.com/developers/applications) → **New Application**.
2. **Bot** tab: click **Reset Token** to get `DISCORD_BOT_TOKEN`, then
   enable **Public Bot** (so it can be invited to other servers).
3. **OAuth2 > General** tab: note `DISCORD_CLIENT_ID` and `DISCORD_CLIENT_SECRET`.
4. **OAuth2 > Redirects** tab: add the dashboard's redirect URI, e.g.
   `https://<your-cloudflare-tunnel-hostname>/callback` (must match
   `WEB_BASE_URL` in `.env`).
5. **General Information** tab: note `DISCORD_APPLICATION_ID` and
   `DISCORD_PUBLIC_KEY`.
6. **OAuth2 > URL Generator** tab: select scopes `bot` + `applications.commands`,
   with minimal permissions (View Channel, Send Messages, Embed Links,
   Manage Events if Scheduled Events sync is needed). The resulting link is
   what you share to install the bot on other servers.

### 2. Fill in `.env`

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

### 3. Run it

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

## Usage

### Slash commands (in Discord)

- `/event-setup` — set the announcement channel, mention role, timezone,
  and default reminder tiers. Requires **Manage Server**.
- `/event-add` — create a new event (title, description, start time,
  optional recurrence, optional max participants). Sends an announcement
  embed with RSVP buttons (Attending/Maybe/Not Attending).
- `/event-list` — list active events with their IDs.
- `/event-delete <id>` — cancel an event (requires **Manage Server**).

### Web dashboard

Open your `WEB_BASE_URL` → **Sign in with Discord**. The servers shown are
the ones where you have Manage Server/Administrator permission **and** the
bot is already installed. From there you can change server settings and
create/cancel events without typing slash commands. The interface language
can be switched EN/ID via the flag icons in the top-right corner, stored in
a preference cookie (not the login session cookie).

### Translator feature

Fill in the "Announcement translation languages" field (in `/event-setup`
or the dashboard) with comma-separated language codes, e.g. `en,ja`. Each
event reminder's title and description are translated via the
LibreTranslate instance running in `docker-compose.yml`, with results
cached in the database to avoid re-translating.

## Security Measures Already in Place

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
- **Secure session cookies**: `HttpOnly`, `SameSite=Lax` (basic CSRF
  mitigation), and `Secure` in production (`COOKIE_SECURE=true`, default).
- **Least privilege**: the bot only requests the `GUILDS` Gateway Intent,
  never reading member message content at all.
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

## Documentation

| Document | Contents |
|---|---|
| [CONTRIBUTING.md](CONTRIBUTING.md) | How to contribute: dev setup, commit conventions, pull request flow. |
| [SECURITY.md](SECURITY.md) | Security policy and how to report a vulnerability. |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | Contributor community conduct rules. |
| [docs/arsitektur.md](docs/arsitektur.md) | Database schema, scheduler flow, and dashboard OAuth2 flow details. |
| [docs/deployment.md](docs/deployment.md) | Docker Compose deployment and the CI/CD pipeline (self-hosted runner). |
| [docs/troubleshooting.md](docs/troubleshooting.md) | Common issues (Discord rate limits, redirect URI, etc.) and fixes. |

## Project Structure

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
└── .github/workflows/           # CI (cargo check/test/fmt) + CD (self-hosted runner)
```

## CI/CD

- `ci.yml` — runs on GitHub-hosted `ubuntu-latest` for every push/PR to
  `main`: `cargo check`, `cargo test`, `cargo fmt --check`.
- `deploy.yml` — runs on a self-hosted runner installed directly on the
  production (Wahana) server on every push to `main`: syncs the source
  (without touching `.env` or the existing Docker volumes), rebuilds
  images, `docker compose up -d`, then verifies every container is running.

See [docs/deployment.md](docs/deployment.md) for details.

## Further Development Notes

- `sqlx` in this project uses runtime queries (`query_as`/`query`, not the
  `query!` macro), so the Docker build never needs a database connection
  during `cargo build`.
- Recurring-event logic is still simple (add days/weeks/~30 days), not full
  RFC5545 — sufficient for ordinary recurring-event needs.
- The dashboard is rendered with plain HTML strings
  (`crates/web/src/templates.rs`), not a template engine like Askama, to
  keep the dependency count small and easy to audit.

## Contributing

Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md) for dev
environment setup, commit conventions, and the pull request flow.

## License

[MIT](LICENSE) © 2026 Sapto Hadi.
