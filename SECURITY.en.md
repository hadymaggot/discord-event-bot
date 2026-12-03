[<img src="https://flagcdn.com/id.svg" width="18" alt="ID"> Indonesia](SECURITY.md) · **<img src="https://flagcdn.com/gb.svg" width="18" alt="EN"> English**

# Security Policy

Thank you for helping keep **Discord Event Bot** secure.

## Supported versions

Security fixes are applied to the `main` branch, which is also the basis
for the production deploy pipeline.

| Version | Supported |
|---|---|
| `main` | ✅ |
| Other forks/branches | ❌ |

## Reporting a vulnerability

**Do not** open a public issue for a security vulnerability.

Use **GitHub Private Vulnerability Reporting**:

1. Open this repository's **Security** tab.
2. Click **Report a vulnerability**.
3. Include details: reproduction steps, impact, affected version/commit,
   and evidence if available.

Reports stay private between you and the maintainer until a fix is
available.

### What to expect

- **Acknowledgement:** usually within 3 business days.
- **Initial assessment & triage:** within 7 business days.
- **Fix & disclosure:** coordinated with the reporter; credit given if
  desired.

## Scope

This covers vulnerabilities **in the bot and dashboard themselves**, for
example:

- Cross-server data leakage (a multi-tenant isolation break, see
  `guild_id` in `crates/db/src/queries.rs`).
- Dashboard authorization bypass (accessing/changing server configuration
  without valid Manage Server/Administrator permission).
- SQL injection, dashboard XSS, or mention abuse
  (`@everyone`/`@here`/role) via event input.
- Leakage of `DISCORD_BOT_TOKEN`, `DISCORD_CLIENT_SECRET`, or other `.env`
  contents via logs, responses, or commits.

## Responsible use

Only run this bot instance for Discord servers you manage or are
authorized to manage. Credentials (`DISCORD_BOT_TOKEN`, `DATABASE_URL`,
etc.) always go through `.env`, never committed or shared outside your own
production environment.
