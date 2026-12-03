**<img src="https://flagcdn.com/id.svg" width="18" alt="ID"> Indonesia** · [<img src="https://flagcdn.com/gb.svg" width="18" alt="EN"> English](SECURITY.en.md)

# Kebijakan Keamanan

Terima kasih sudah membantu menjaga keamanan **Discord Event Bot**.

## Versi yang didukung

Perbaikan keamanan diterapkan pada cabang `main`, yang juga menjadi dasar
pipeline deploy produksi.

| Versi | Didukung |
|---|---|
| `main` | ✅ |
| Fork/branch lain | ❌ |

## Melaporkan kerentanan

**Jangan** membuka issue publik untuk kerentanan keamanan.

Gunakan **GitHub Private Vulnerability Reporting**:

1. Buka tab **Security** repo ini.
2. Klik **Report a vulnerability**.
3. Isi detail: langkah reproduksi, dampak, versi/commit yang terpengaruh, dan bukti bila ada.

Laporan bersifat privat antara Anda dan maintainer sampai perbaikan tersedia.

### Yang bisa diharapkan

- **Konfirmasi penerimaan:** biasanya dalam 3 hari kerja.
- **Penilaian awal & triase:** dalam 7 hari kerja.
- **Perbaikan & disclosure:** dikoordinasikan bersama pelapor; kredit diberikan bila diinginkan.

## Cakupan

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

## Penggunaan yang bertanggung jawab

Jalankan instance bot ini hanya untuk server Discord yang Anda kelola atau
berwenang mengelola. Kredensial (`DISCORD_BOT_TOKEN`, `DATABASE_URL`, dsb.)
selalu lewat `.env`, tidak pernah di-commit atau dibagikan di luar
environment produksi Anda.
