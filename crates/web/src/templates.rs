use chrono::Datelike;
use db::models::{Event, GuildConfig, RsvpCounts};

use crate::auth::ManagedGuild;
use crate::i18n::{t, Lang};

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn login_js() -> &'static str {
    r#"
function b64urlToBytes(b64url) {
  var pad = '='.repeat((4 - b64url.length % 4) % 4);
  var b64 = (b64url + pad).replace(/-/g, '+').replace(/_/g, '/');
  var raw = atob(b64);
  var arr = new Uint8Array(raw.length);
  for (var i = 0; i < raw.length; i++) arr[i] = raw.charCodeAt(i);
  return arr;
}
function bytesToB64url(buf) {
  var bytes = new Uint8Array(buf);
  var str = '';
  for (var i = 0; i < bytes.length; i++) str += String.fromCharCode(bytes[i]);
  return btoa(str).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}
async function loginWithPasskey(silent) {
  var statusEl = document.getElementById('passkey-status');
  var reveal = document.getElementById('discord-login-reveal');
  if (!silent) statusEl.textContent = '...';
  try {
    var startResp = await fetch('/webauthn/login/start', { method: 'POST' });
    if (!startResp.ok) throw new Error('start-failed');
    var data = await startResp.json();
    var pk = data.publicKey;
    pk.challenge = b64urlToBytes(pk.challenge);
    if (pk.allowCredentials) {
      pk.allowCredentials = pk.allowCredentials.map(function (c) {
        return Object.assign({}, c, { id: b64urlToBytes(c.id) });
      });
    }
    var cred = await navigator.credentials.get({ publicKey: pk, mediation: 'optional' });
    var body = {
      ceremony_id: data.ceremony_id,
      credential: {
        id: cred.id,
        rawId: bytesToB64url(cred.rawId),
        type: cred.type,
        response: {
          authenticatorData: bytesToB64url(cred.response.authenticatorData),
          clientDataJSON: bytesToB64url(cred.response.clientDataJSON),
          signature: bytesToB64url(cred.response.signature),
          userHandle: cred.response.userHandle ? bytesToB64url(cred.response.userHandle) : null
        },
        extensions: {}
      }
    };
    var finishResp = await fetch('/webauthn/login/finish', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body)
    });
    if (!finishResp.ok) throw new Error('finish-failed');
    window.location = '/';
  } catch (e) {
    if (!silent) statusEl.textContent = '__ERR_LABEL__';
    reveal.style.display = 'block';
  }
}
window.addEventListener('DOMContentLoaded', function () { loginWithPasskey(true); });
"#
}

fn register_js() -> &'static str {
    r#"
function b64urlToBytes(b64url) {
  var pad = '='.repeat((4 - b64url.length % 4) % 4);
  var b64 = (b64url + pad).replace(/-/g, '+').replace(/_/g, '/');
  var raw = atob(b64);
  var arr = new Uint8Array(raw.length);
  for (var i = 0; i < raw.length; i++) arr[i] = raw.charCodeAt(i);
  return arr;
}
function bytesToB64url(buf) {
  var bytes = new Uint8Array(buf);
  var str = '';
  for (var i = 0; i < bytes.length; i++) str += String.fromCharCode(bytes[i]);
  return btoa(str).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}
async function registerPasskey() {
  var statusEl = document.getElementById('passkey-status');
  statusEl.textContent = '...';
  try {
    var startResp = await fetch('/webauthn/register/start', { method: 'POST' });
    if (!startResp.ok) throw new Error('start-failed');
    var data = await startResp.json();
    var pk = data.publicKey;
    pk.challenge = b64urlToBytes(pk.challenge);
    pk.user.id = b64urlToBytes(pk.user.id);
    if (pk.excludeCredentials) {
      pk.excludeCredentials = pk.excludeCredentials.map(function (c) {
        return Object.assign({}, c, { id: b64urlToBytes(c.id) });
      });
    }
    var cred = await navigator.credentials.create({ publicKey: pk });
    var body = {
      id: cred.id,
      rawId: bytesToB64url(cred.rawId),
      type: cred.type,
      response: {
        attestationObject: bytesToB64url(cred.response.attestationObject),
        clientDataJSON: bytesToB64url(cred.response.clientDataJSON)
      },
      extensions: {}
    };
    var finishResp = await fetch('/webauthn/register/finish', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body)
    });
    if (!finishResp.ok) throw new Error('finish-failed');
    window.location = '/passkey/setup';
  } catch (e) {
    statusEl.textContent = '__ERR_LABEL__';
  }
}
"#
}

pub fn esc(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn guild_icon_html(guild_id: u64, name: &str, icon: Option<&str>, size: u32) -> String {
    match icon {
        Some(hash) => format!(
            r#"<img src="https://cdn.discordapp.com/icons/{guild_id}/{hash}.webp?size=128" width="{size}" height="{size}" alt="" style="border-radius:50%;display:block;flex-shrink:0">"#,
        ),
        None => {
            let initial = name
                .chars()
                .next()
                .unwrap_or('#')
                .to_uppercase()
                .to_string();
            let font_size = (size as f32 * 0.42) as u32;
            format!(
                r#"<span class="guild-icon-fallback" style="width:{size}px;height:{size}px;font-size:{font_size}px;flex-shrink:0">{}</span>"#,
                esc(&initial)
            )
        }
    }
}

fn layout(lang: Lang, title: &str, body: &str, show_logout: bool, show_back: bool) -> String {
    let en_current = if lang == Lang::En {
        r#" aria-current="page""#
    } else {
        ""
    };
    let id_current = if lang == Lang::Id {
        r#" aria-current="page""#
    } else {
        ""
    };
    let back_link = if show_back {
        format!(
            r#"<a href="/">&larr; {}</a>"#,
            t(lang, "Server List", "Daftar Server")
        )
    } else {
        String::new()
    };
    let logout_btn = if show_logout {
        format!(
            r#"<a href="/logout" class="btn btn-sm">{}</a>"#,
            t(lang, "Log out", "Keluar")
        )
    } else {
        String::new()
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="{lang_code}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} — Event Bot Dashboard</title>
<link rel="icon" href="https://hadymaggot.github.io/assets/images/ico2.png" type="image/png">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@400;600;700&family=Poppins:wght@400;500;600;700&display=swap" rel="stylesheet">
<style>
:root{{
  --primary:#7AC55A; --secondary:#C3DB65; --dark:#121212; --text:#f3f5f3; --muted:#9bb39b;
  --line:rgba(122,197,90,.22); --mono:'JetBrains Mono',monospace; --sans:'Poppins',sans-serif;
}}
*{{box-sizing:border-box}}
body{{
  margin:0;color:var(--text);font-family:var(--sans);line-height:1.6;min-height:100vh;
  background:radial-gradient(760px 420px at 50% -10%, rgba(122,197,90,.08), transparent 62%), var(--dark);
  padding-bottom:2.5rem;
}}
a{{color:var(--primary);text-decoration:none}}
a:hover{{text-decoration:underline}}
.topbar{{display:flex;align-items:center;min-height:2.3rem;gap:1rem;padding:1rem 1.4rem;font-family:var(--mono);font-size:.82rem}}
.topbar a{{color:var(--muted);display:inline-flex;align-items:center}}
.topbar a:hover{{color:var(--primary)}}
.tb-right{{margin-left:auto;display:flex;align-items:center;gap:1rem;height:1.75rem}}
.tb-lang{{display:flex;align-items:center;gap:.5rem;height:100%}}
.tb-lang a{{display:flex;align-items:center;justify-content:center;height:100%}}
.tb-lang img{{display:block;border-radius:2px}}
.tb-lang a[aria-current]{{opacity:1}}
.tb-lang a:not([aria-current]){{opacity:.55}}
.tb-lang a:hover{{opacity:1}}
.btn-sm{{margin-top:0;height:100%;padding:0 .75rem;font-size:.72rem;line-height:1}}
.wrap{{max-width:880px;margin:0 auto;padding:0 1.2rem}}
.card{{
  background:linear-gradient(180deg,rgba(24,28,24,.84),rgba(16,16,16,.86));
  border:1px solid var(--line);border-radius:16px;padding:1.7rem 1.9rem;margin-bottom:1.2rem;
  box-shadow:0 20px 60px rgba(0,0,0,.4);
}}
h1{{font-size:1.7rem;font-weight:700;margin:0 0 .5rem;letter-spacing:-.01em;color:var(--text)}}
.guild-header{{display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:1rem}}
.guild-identity{{display:flex;align-items:center;gap:.8rem;min-width:0}}
.guild-identity h1{{margin:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}
.guild-actions{{display:flex;gap:.6rem;flex-wrap:wrap}}
h2{{font-family:var(--mono);font-size:.78rem;letter-spacing:.08em;text-transform:uppercase;color:var(--secondary);margin:0 0 1.1rem;font-weight:600}}
label{{display:block;margin-top:1rem;font-weight:600;font-size:.85rem;color:#d4ddd4}}
input, select, textarea{{
  width:100%;padding:.6rem .75rem;margin-top:.4rem;border:1px solid var(--line);border-radius:8px;
  background:rgba(255,255,255,.04);color:var(--text);font-family:var(--sans);font-size:.92rem;
}}
input:focus, select:focus, textarea:focus{{outline:none;border-color:var(--primary)}}
select option{{background:#161a16;color:var(--text)}}
button, .btn{{
  display:inline-flex;align-items:center;gap:.4rem;border:1px solid rgba(122,197,90,.5);color:var(--primary);
  background:transparent;padding:.55rem 1.15rem;border-radius:9px;font-family:var(--mono);font-size:.83rem;
  font-weight:600;cursor:pointer;transition:background-color .2s,border-color .2s;margin-top:1.1rem;text-decoration:none;
}}
button:hover, .btn:hover{{background:rgba(122,197,90,.1);border-color:var(--primary);text-decoration:none}}
button[type=submit]{{background:var(--primary);color:#0c1a0c;border-color:var(--primary)}}
button[type=submit]:hover{{background:var(--secondary)}}
button.danger{{border-color:rgba(255,138,61,.5);color:#ff8a3d}}
button.danger:hover{{background:rgba(255,138,61,.12);border-color:#ff8a3d}}
table{{width:100%;border-collapse:collapse;margin-top:.6rem;font-size:.88rem}}
th, td{{text-align:left;padding:.6rem .4rem;border-bottom:1px solid var(--line);vertical-align:middle}}
th{{font-family:var(--mono);font-size:.7rem;letter-spacing:.06em;text-transform:uppercase;color:var(--muted);font-weight:600}}
.guild-table th:first-child, .guild-table td:first-child{{width:2.6rem}}
.guild-table th:last-child, .guild-table td:last-child{{width:1%;white-space:nowrap;text-align:right}}
.muted{{color:var(--muted);font-size:.85rem}}
.mono{{font-family:var(--mono)}}
.guild-icon-fallback{{display:flex;align-items:center;justify-content:center;width:28px;height:28px;border-radius:50%;background:rgba(122,197,90,.15);color:var(--primary);font-family:var(--mono);font-size:.75rem;font-weight:700}}
.collapsible{{display:none;margin-top:1.1rem}}
.collapsible.open{{display:block}}
.toggle-btn{{margin-top:0}}
.toggle-btn[aria-expanded="true"]{{background:rgba(122,197,90,.1)}}
.brand{{display:flex;align-items:center;gap:.5rem;font-family:var(--mono);font-size:.78rem;color:var(--secondary);opacity:.9;margin:0 0 .9rem}}
.cyberpunk-footer{{position:fixed;bottom:.4rem;left:0;width:100%;padding:0 1rem;text-align:center;font-family:var(--mono);font-size:.78rem;line-height:1.3;z-index:999;pointer-events:none}}
.footer-content{{display:inline-block;padding:.2rem .9rem;color:var(--text);background-color:rgba(18,18,18,.35);border:1px solid rgba(122,197,90,.25);border-radius:999px;backdrop-filter:blur(10px) saturate(140%);pointer-events:auto}}
.footer-content p{{margin:0}}
.glow-text{{color:var(--primary);text-shadow:0 0 5px var(--primary)}}
</style>
<script>
function toggleFit(id, btn) {{
  var el = document.getElementById(id);
  var open = el.classList.toggle('open');
  btn.setAttribute('aria-expanded', open ? 'true' : 'false');
}}
</script>
</head>
<body>
<header class="topbar">
{back_link}
<span class="tb-right">
<span class="tb-lang">
<a href="/lang/en" hreflang="en" lang="en" title="English"{en_current}><img src="https://flagcdn.com/gb.svg" width="20" alt="English"></a>
<a href="/lang/id" hreflang="id" lang="id" title="Indonesia"{id_current}><img src="https://flagcdn.com/id.svg" width="20" alt="Indonesia"></a>
</span>
{logout_btn}
</span>
</header>
<main class="wrap">
{body}
</main>
<footer class="cyberpunk-footer">
<div class="footer-content">
<p><span class="glow-text">anak8awan9hs</span> &#9760;&#65039; {year}</p>
</div>
</footer>
</body>
</html>"#,
        lang_code = lang.as_str(),
        year = chrono::Utc::now().year(),
    )
}

pub fn page_login(lang: Lang) -> String {
    let heading = t(
        lang,
        "Discord Event Bot — Dashboard",
        "Bot Event Discord — Dashboard",
    );
    let desc = t(
        lang,
        "Sign in with your passkey to manage events on the servers you administer.",
        "Masuk dengan passkey untuk mengatur event di server yang kamu kelola.",
    );
    let passkey_cta = t(lang, "Sign in with passkey", "Masuk dengan passkey");
    let fallback_desc = t(
        lang,
        "No passkey on this device, or it didn't work? Requesting access signs you in with Discord first; the owner must approve before you can manage anything.",
        "Tidak ada passkey di perangkat ini, atau gagal? Meminta akses akan login lewat Discord dulu; pemilik harus menyetujui sebelum kamu bisa mengelola apa pun.",
    );
    let discord_cta = t(
        lang,
        "Request access with Discord",
        "Minta akses lewat Discord",
    );
    let js = login_js().replace(
        "__ERR_LABEL__",
        t(
            lang,
            "Passkey sign-in failed or was cancelled.",
            "Login passkey gagal atau dibatalkan.",
        ),
    );

    layout(
        lang,
        t(lang, "Sign in", "Masuk"),
        &format!(
            r#"<div class="card">
<p class="brand">&gt;_ ~/discord-event-bot</p>
<h1>{heading}</h1>
<p>{desc}</p>
<button type="button" id="passkey-btn" onclick="loginWithPasskey(false)">{passkey_cta}</button>
<p id="passkey-status" class="muted mono" style="margin-top:.8rem"></p>
<div id="discord-login-reveal" style="display:none;margin-top:1rem">
<p class="muted">{fallback_desc}</p>
<a href="/login"><button type="button">{discord_cta}</button></a>
</div>
</div>
<script>{js}</script>"#
        ),
        false,
        false,
    )
}

pub fn page_pending(lang: Lang, username: &str) -> String {
    let heading = t(lang, "Waiting for approval", "Menunggu persetujuan");
    let desc = t(
        lang,
        "Your access request was received. The dashboard owner needs to approve your account before you can manage any server. Try signing in again later to check whether you've been approved.",
        "Permintaan akses kamu sudah diterima. Pemilik dashboard perlu menyetujui akun kamu dulu sebelum kamu bisa mengelola server apa pun. Coba masuk lagi nanti untuk memeriksa apakah kamu sudah disetujui.",
    );

    layout(
        lang,
        t(lang, "Pending Approval", "Menunggu Persetujuan"),
        &format!(
            r#"<div class="card">
<p class="brand">&gt;_ ~/discord-event-bot</p>
<h1>{heading}</h1>
<p class="muted">{signed_in_as} {username_esc}</p>
<p>{desc}</p>
<a href="/login" class="btn btn-sm">{try_again}</a>
</div>"#,
            signed_in_as = t(lang, "Signed in as", "Masuk sebagai"),
            username_esc = esc(username),
            try_again = t(lang, "Try again", "Coba lagi"),
        ),
        false,
        false,
    )
}

pub fn page_passkey_setup(lang: Lang, creds: &[db::models::WebauthnCredentialRow]) -> String {
    let heading = t(lang, "Passkey", "Passkey");
    let desc = t(
        lang,
        "A passkey lets you sign in on this device without going through Discord every time. Set one up below.",
        "Passkey memungkinkan kamu masuk di perangkat ini tanpa lewat Discord setiap kali. Siapkan di bawah ini.",
    );
    let cta = t(lang, "Register a new passkey", "Daftarkan passkey baru");

    let list = if creds.is_empty() {
        format!(
            r#"<p class="muted">{}</p>"#,
            t(
                lang,
                "No passkeys registered yet.",
                "Belum ada passkey terdaftar."
            )
        )
    } else {
        let delete_label = t(lang, "Remove", "Hapus");
        let rows = creds
            .iter()
            .map(|c| {
                let id_hex = hex_encode(&c.credential_id);
                format!(
                    r#"<tr>
<td>{}</td>
<td class="muted">{}</td>
<td>
<form method="post" action="/passkey/{id_hex}/delete" style="margin:0">
<button class="danger" type="submit">{delete_label}</button>
</form>
</td>
</tr>"#,
                    esc(c.label.as_deref().unwrap_or("Passkey")),
                    c.created_at.format("%Y-%m-%d %H:%M UTC"),
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            r#"<table><tr><th>{}</th><th>{}</th><th></th></tr>{rows}</table>"#,
            t(lang, "Label", "Label"),
            t(lang, "Registered", "Didaftarkan"),
        )
    };

    let js = register_js().replace(
        "__ERR_LABEL__",
        t(
            lang,
            "Failed to register passkey.",
            "Gagal mendaftarkan passkey.",
        ),
    );

    layout(
        lang,
        heading,
        &format!(
            r#"<div class="card">
<h1>{heading}</h1>
<p>{desc}</p>
<button type="button" onclick="registerPasskey()">{cta}</button>
<p id="passkey-status" class="muted mono"></p>
{list}
</div>
<script>{js}</script>"#
        ),
        true,
        true,
    )
}

pub fn page_admin_approvals(lang: Lang, admins: &[db::models::DashboardAdmin]) -> String {
    let heading = t(lang, "Admin Approvals", "Persetujuan Admin");
    let owner_label = t(lang, "Owner", "Pemilik");
    let approved_label = t(lang, "Approved", "Disetujui");
    let pending_label = t(lang, "Pending", "Menunggu");
    let approve_label = t(lang, "Approve", "Setujui");
    let revoke_label = t(lang, "Revoke", "Cabut");

    let rows = admins
        .iter()
        .map(|a| {
            let status = if a.is_owner {
                owner_label
            } else if a.approved {
                approved_label
            } else {
                pending_label
            };
            let action = if a.is_owner {
                String::new()
            } else if a.approved {
                format!(
                    r#"<form method="post" action="/admin/approvals/{}/revoke" style="margin:0"><button class="danger" type="submit">{revoke_label}</button></form>"#,
                    a.discord_user_id
                )
            } else {
                format!(
                    r#"<form method="post" action="/admin/approvals/{}/approve" style="margin:0"><button type="submit">{approve_label}</button></form>"#,
                    a.discord_user_id
                )
            };
            format!(
                r#"<tr><td>{}</td><td class="mono muted">{}</td><td>{status}</td><td>{action}</td></tr>"#,
                esc(&a.username),
                a.discord_user_id,
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    layout(
        lang,
        heading,
        &format!(
            r#"<div class="card">
<h1>{heading}</h1>
<table>
<tr><th>{}</th><th>{}</th><th>{}</th><th></th></tr>
{rows}
</table>
</div>"#,
            t(lang, "User", "Pengguna"),
            t(lang, "Discord ID", "ID Discord"),
            t(lang, "Status", "Status"),
        ),
        true,
        true,
    )
}

pub fn page_home(
    lang: Lang,
    username: &str,
    guilds: &[ManagedGuild],
    has_passkey: bool,
    is_owner: bool,
    pending_count: usize,
) -> String {
    let rows = if guilds.is_empty() {
        format!(
            r#"<p class="muted">{}</p>"#,
            t(
                lang,
                "No servers you can manage were found here. Make sure the bot is invited to that server and you have Manage Server / Administrator permission.",
                "Tidak ada server yang bisa kamu kelola di sini. Pastikan bot sudah di-invite ke server tersebut dan kamu punya izin Manage Server / Administrator.",
            )
        )
    } else {
        let owner_label = t(lang, "Owner", "Pemilik");
        let admin_label = t(lang, "Admin", "Admin");
        let manage_label = t(lang, "Manage", "Kelola");

        let body_rows = guilds
            .iter()
            .map(|g| {
                let icon_html = guild_icon_html(g.id, &g.name, g.icon.as_deref(), 28);
                let member_count = g
                    .member_count
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "—".to_string());
                let role_label = if g.owner { owner_label } else { admin_label };

                format!(
                    r#"<tr>
<td>{icon_html}</td>
<td>{}</td>
<td class="mono muted">{}</td>
<td>{member_count}</td>
<td>{role_label}</td>
<td><a href="/guild/{}" class="btn btn-sm">{manage_label}</a></td>
</tr>"#,
                    esc(&g.name),
                    g.id,
                    g.id,
                )
            })
            .collect::<Vec<_>>()
            .join("\n");

        format!(
            r#"<table class="guild-table">
<thead><tr>
<th></th>
<th>{name_label}</th>
<th>{id_label}</th>
<th>{member_label}</th>
<th>{role_label_head}</th>
<th></th>
</tr></thead>
<tbody>{body_rows}</tbody>
</table>"#,
            name_label = t(lang, "Server", "Server"),
            id_label = t(lang, "Server ID", "ID Server"),
            member_label = t(lang, "Members", "Anggota"),
            role_label_head = t(lang, "Your Role", "Peran Kamu"),
        )
    };

    let passkey_banner = if has_passkey {
        String::new()
    } else {
        format!(
            r#"<div class="card"><p>{}</p><a href="/passkey/setup" class="btn btn-sm">{}</a></div>"#,
            t(
                lang,
                "You don't have a passkey yet. Set one up so you can sign in without Discord next time.",
                "Kamu belum punya passkey. Siapkan supaya bisa masuk tanpa Discord lain kali.",
            ),
            t(lang, "Set up passkey", "Siapkan passkey"),
        )
    };
    let admin_link = if is_owner {
        let badge = if pending_count > 0 {
            format!(" ({pending_count})")
        } else {
            String::new()
        };
        format!(
            r#"<a href="/admin/approvals" class="btn btn-sm">{}{badge}</a>"#,
            t(lang, "Admin Approvals", "Persetujuan Admin")
        )
    } else {
        String::new()
    };

    layout(
        lang,
        t(lang, "Server List", "Daftar Server"),
        &format!(
            r#"{passkey_banner}<div class="card">
<div class="guild-header">
<h1>{} {}</h1>
<div class="guild-actions">
<a href="/passkey/setup" class="btn btn-sm">{}</a>
{admin_link}
</div>
</div>
<h2>{}</h2>
{rows}
</div>"#,
            t(lang, "Hello,", "Halo,"),
            esc(username),
            t(lang, "Passkey", "Passkey"),
            t(lang, "Servers you manage", "Server yang kamu kelola"),
        ),
        true,
        false,
    )
}

fn select_options(items: &[(u64, String)], selected: Option<i64>) -> String {
    items
        .iter()
        .map(|(id, name)| {
            let is_selected = selected == Some(*id as i64);
            format!(
                r#"<option value="{id}"{}>{}</option>"#,
                if is_selected { " selected" } else { "" },
                esc(name)
            )
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn page_guild(
    lang: Lang,
    guild_id: u64,
    guild_name: &str,
    guild_icon: Option<&str>,
    config: Option<&GuildConfig>,
    channels: &[(u64, String)],
    roles: &[(u64, String)],
    events: &[(Event, RsvpCounts)],
) -> String {
    let icon_html = guild_icon_html(guild_id, guild_name, guild_icon, 40);
    let announce_selected = config.and_then(|c| c.announce_channel_id);
    let role_selected = config.and_then(|c| c.mention_role_id);
    let timezone = config
        .map(|c| c.timezone.clone())
        .unwrap_or_else(|| "Asia/Jakarta".to_string());
    let reminders = config
        .map(|c| {
            c.default_reminder_minutes
                .iter()
                .map(|m| m.to_string())
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_else(|| "1440,60,10,0".to_string());
    let translate_languages = config
        .map(|c| c.translate_languages.join(","))
        .unwrap_or_default();

    let role_options = format!(
        r#"<option value="">{}</option>{}"#,
        t(lang, "(none)", "(tidak ada)"),
        select_options(roles, role_selected)
    );

    let event_rows = if events.is_empty() {
        format!(
            r#"<tr><td colspan="4" class="muted">{}</td></tr>"#,
            t(
                lang,
                "No events scheduled yet.",
                "Belum ada event terjadwal."
            )
        )
    } else {
        let yes_label = t(lang, "Yes", "Hadir");
        let maybe_label = t(lang, "Maybe", "Mungkin");
        let no_label = t(lang, "No", "Tidak");
        let cancel_label = t(lang, "Cancel", "Batalkan");

        events
            .iter()
            .map(|(event, counts)| {
                format!(
                    r#"<tr>
<td>{}</td>
<td>{}</td>
<td>{yes_label} {} / {maybe_label} {} / {no_label} {}</td>
<td>
<form method="post" action="/guild/{guild_id}/events/{}/delete" style="margin:0">
<button class="danger" type="submit">{cancel_label}</button>
</form>
</td>
</tr>"#,
                    esc(&event.title),
                    event.start_time_utc.format("%Y-%m-%d %H:%M UTC"),
                    counts.yes,
                    counts.maybe,
                    counts.no,
                    event.id
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    layout(
        lang,
        guild_name,
        &format!(
            r#"<div class="card">
<div class="guild-header">
<div class="guild-identity">
{icon_html}
<h1>{guild_name_esc}</h1>
</div>
<div class="guild-actions">
<button type="button" class="btn toggle-btn" aria-expanded="false" onclick="toggleFit('settings-panel', this)">&gt;_ {settings_heading}</button>
<button type="button" class="btn toggle-btn" aria-expanded="false" onclick="toggleFit('event-panel', this)">&gt;_ {new_event_heading}</button>
</div>
</div>
<div id="settings-panel" class="collapsible">
<form method="post" action="/guild/{guild_id}/config">
<label>{announce_label}</label>
<select name="announce_channel_id" required>
<option value="">{choose_channel}</option>
{channel_options}
</select>

<label>{role_label}</label>
<select name="mention_role_id">
{role_options}
</select>

<label>{timezone_label}</label>
<input type="text" name="timezone" value="{timezone_esc}" required>

<label>{reminders_label}</label>
<input type="text" name="default_reminder_minutes" value="{reminders_esc}" required>

<label>{translate_label}</label>
<input type="text" name="translate_languages" value="{translate_languages_esc}" placeholder="en,ja">

<button type="submit">{save_settings}</button>
</form>
</div>

<div id="event-panel" class="collapsible">
<form method="post" action="/guild/{guild_id}/events">
<label>{title_label}</label>
<input type="text" name="title" required>

<label>{description_label}</label>
<textarea name="description" rows="3"></textarea>

<label>{start_time_label}</label>
<input type="text" name="start_time" placeholder="2026-12-05 20:00" required>

<label>{recurrence_label}</label>
<select name="recurrence">
<option value="none">{recurrence_none}</option>
<option value="daily">{recurrence_daily}</option>
<option value="weekly">{recurrence_weekly}</option>
<option value="monthly">{recurrence_monthly}</option>
</select>

<label>{max_participants_label}</label>
<input type="number" name="max_participants" min="1">

<button type="submit">{create_event}</button>
</form>
</div>
</div>

<div class="card">
<h2>{scheduled_heading}</h2>
<table>
<tr><th>{col_title}</th><th>{col_start}</th><th>{col_rsvp}</th><th></th></tr>
{event_rows}
</table>
</div>"#,
            guild_name_esc = esc(guild_name),
            settings_heading = t(lang, "Server Settings", "Pengaturan Server"),
            announce_label = t(lang, "Announcement Channel", "Channel Pengumuman"),
            choose_channel = t(lang, "(choose a channel)", "(pilih channel)"),
            channel_options = select_options(channels, announce_selected),
            role_label = t(lang, "Role to mention (optional)", "Role yang di-mention (opsional)"),
            timezone_label = t(lang, "Timezone (IANA name, e.g. Asia/Jakarta)", "Timezone (nama IANA, contoh: Asia/Jakarta)"),
            timezone_esc = esc(&timezone),
            reminders_label = t(lang, "Default reminders (minutes, comma-separated)", "Reminder default (menit, pisah koma)"),
            reminders_esc = esc(&reminders),
            translate_label = t(
                lang,
                "Announcement translation languages (language codes, comma-separated, leave empty if not needed)",
                "Bahasa terjemahan pengumuman (kode bahasa, pisah koma, kosongkan jika tidak perlu)",
            ),
            translate_languages_esc = esc(&translate_languages),
            save_settings = t(lang, "Save Settings", "Simpan Pengaturan"),
            new_event_heading = t(lang, "Create New Event", "Buat Event Baru"),
            title_label = t(lang, "Title", "Judul"),
            description_label = t(lang, "Description", "Deskripsi"),
            start_time_label = t(
                lang,
                "Start time (YYYY-MM-DD HH:MM, in the server timezone above)",
                "Waktu Mulai (YYYY-MM-DD HH:MM, sesuai timezone server di atas)",
            ),
            recurrence_label = t(lang, "Recurrence", "Berulang"),
            recurrence_none = t(lang, "No recurrence", "Tidak berulang"),
            recurrence_daily = t(lang, "Daily", "Harian"),
            recurrence_weekly = t(lang, "Weekly", "Mingguan"),
            recurrence_monthly = t(lang, "Monthly", "Bulanan"),
            max_participants_label = t(lang, "Max participants (optional)", "Maksimal peserta (opsional)"),
            create_event = t(lang, "Create Event", "Buat Event"),
            scheduled_heading = t(lang, "Scheduled Events", "Event Terjadwal"),
            col_title = t(lang, "Title", "Judul"),
            col_start = t(lang, "Start Time", "Waktu Mulai"),
            col_rsvp = "RSVP",
        ),
        true,
        true,
    )
}
