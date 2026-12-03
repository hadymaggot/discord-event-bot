**[<img src="https://flagcdn.com/id.svg" width="18" alt="ID"> Indonesia](#bahasa-indonesia)** · **[<img src="https://flagcdn.com/gb.svg" width="18" alt="EN"> English](#english)**

# Kebijakan Keamanan / Security Policy

## <a id="bahasa-indonesia"></a><img src="https://flagcdn.com/id.svg" width="20" alt="ID"> Bahasa Indonesia

Terima kasih sudah membantu menjaga keamanan **Discord Event Bot**.

### Versi yang didukung

Perbaikan keamanan diterapkan pada cabang `main`, yang juga menjadi dasar
pipeline deploy produksi.

| Versi | Didukung |
|---|---|
| `main` | ✅ |
| Fork/branch lain | ❌ |

### Melaporkan kerentanan

**Jangan** membuka issue publik untuk kerentanan keamanan.

Gunakan **GitHub Private Vulnerability Reporting**:

1. Buka tab **Security** repo ini.
2. Klik **Report a vulnerability**.
3. Isi detail: langkah reproduksi, dampak, versi/commit yang terpengaruh, dan bukti bila ada.

Laporan bersifat privat antara Anda dan maintainer sampai perbaikan tersedia.

#### Yang bisa diharapkan

- **Konfirmasi penerimaan:** biasanya dalam 3 hari kerja.
- **Penilaian awal & triase:** dalam 7 hari kerja.
- **Perbaikan & disclosure:** dikoordinasikan bersama pelapor; kredit diberikan bila diinginkan.

### Cakupan

Yang dimaksud di sini adalah kerentanan **pada bot dan dashboard itu
sendiri**, misalnya:

- Kebocoran data antar server Discord (pelanggaran isolasi multi-tenant,
  lihat `guild_id` di `crates/db/src/queries.rs`).
- Bypass otorisasi dashboard (mengakses/mengubah konfigurasi server tanpa
  izin Manage Server/Administrator yang valid).
- SQL injection, XSS pada dashboard, atau penyalahgunaan mention
  (`@everyone`/`@here`/role) lewat input event.
- Kebocoran `DISCORD_BOT_TOKEN`, `DISCORD_CLIENT_SECRET`, atau isi `.env`
  lain lewat log, response, atau commit.

### Penggunaan yang bertanggung jawab

Jalankan instance bot ini hanya untuk server Discord yang Anda kelola atau
berwenang mengelola. Kredensial (`DISCORD_BOT_TOKEN`, `DATABASE_URL`, dsb.)
selalu lewat `.env`, tidak pernah di-commit atau dibagikan di luar
environment produksi Anda.

## <a id="english"></a><img src="https://flagcdn.com/gb.svg" width="20" alt="EN"> English

Thank you for helping keep **Discord Event Bot** secure.

### Supported versions

Security fixes are applied to the `main` branch, which is also the basis
for the production deploy pipeline.

| Version | Supported |
|---|---|
| `main` | ✅ |
| Other forks/branches | ❌ |

### Reporting a vulnerability

**Do not** open a public issue for a security vulnerability.

Use **GitHub Private Vulnerability Reporting**:

1. Open this repository's **Security** tab.
2. Click **Report a vulnerability**.
3. Include details: reproduction steps, impact, affected version/commit,
   and evidence if available.

Reports stay private between you and the maintainer until a fix is
available.

#### What to expect

- **Acknowledgement:** usually within 3 business days.
- **Initial assessment & triage:** within 7 business days.
- **Fix & disclosure:** coordinated with the reporter; credit given if
  desired.

### Scope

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

### Responsible use

Only run this bot instance for Discord servers you manage or are
authorized to manage. Credentials (`DISCORD_BOT_TOKEN`, `DATABASE_URL`,
etc.) always go through `.env`, never committed or shared outside your own
production environment.
