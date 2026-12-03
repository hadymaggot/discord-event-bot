use chrono::Datelike;
use db::models::{Event, GuildCollaborator, GuildConfig, RsvpCounts};

use crate::auth::ManagedGuild;
use crate::i18n::{t, Lang};

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Languages bundled by LibreTranslate's default model set -- used both to render the
/// dropdown options and to look up a display name for a language code already saved in a
/// guild's config. English stays in the list: an event's title/description can be written in
/// any language (there's no source-language detection yet), so "translate to English" is a
/// legitimate target, not just a redundant no-op.
const LANGUAGE_OPTIONS: &[(&str, &str)] = &[
    ("ar", "Arabic"),
    ("az", "Azerbaijani"),
    ("zh", "Chinese"),
    ("cs", "Czech"),
    ("nl", "Dutch"),
    ("en", "English"),
    ("eo", "Esperanto"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("de", "German"),
    ("el", "Greek"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hu", "Hungarian"),
    ("id", "Indonesian"),
    ("ga", "Irish"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("fa", "Persian"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("ru", "Russian"),
    ("sk", "Slovak"),
    ("es", "Spanish"),
    ("sv", "Swedish"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("vi", "Vietnamese"),
];

fn language_name(code: &str) -> String {
    LANGUAGE_OPTIONS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, n)| n.to_string())
        .unwrap_or_else(|| code.to_string())
}

/// Common reminder offsets (minutes before an event) offered as presets; an admin can still
/// add any other custom minute value through the free-entry input next to the dropdown.
const REMINDER_PRESETS: &[i64] = &[0, 5, 10, 15, 30, 60, 180, 1440, 2880, 10080];

fn reminder_label(lang: Lang, minutes: i64) -> String {
    if minutes == 0 {
        return t(lang, "At start", "Saat mulai").to_string();
    }
    if minutes % 10080 == 0 {
        return format!(
            "{} {}",
            minutes / 10080,
            t(lang, "week(s) before", "minggu sebelumnya")
        );
    }
    if minutes % 1440 == 0 {
        return format!(
            "{} {}",
            minutes / 1440,
            t(lang, "day(s) before", "hari sebelumnya")
        );
    }
    if minutes % 60 == 0 {
        return format!(
            "{} {}",
            minutes / 60,
            t(lang, "hour(s) before", "jam sebelumnya")
        );
    }
    format!(
        "{minutes} {}",
        t(lang, "minute(s) before", "menit sebelumnya")
    )
}

/// Small Discord-markdown formatting toolbar (Bold/Italic/Underline/Strikethrough, plus
/// bullet/numbered list for multi-line fields) shown above a text input/textarea. Wraps the
/// current text selection in the target field with markdown syntax client-side -- the stored
/// value stays plain markdown text, matching what Discord's embed renderer actually supports.
fn format_toolbar(lang: Lang, target_id: &str, include_lists: bool) -> String {
    let list_buttons = if include_lists {
        format!(
            r#"<button type="button" class="btn toolbar-btn" onclick="applyListPrefix('{target_id}', false)" title="{bullet_title}">&bull;</button>
<button type="button" class="btn toolbar-btn" onclick="applyListPrefix('{target_id}', true)" title="{numbered_title}">1.</button>"#,
            bullet_title = t(lang, "Bullet list", "Bullet list"),
            numbered_title = t(lang, "Numbered list", "Daftar bernomor"),
        )
    } else {
        String::new()
    };
    format!(
        r#"<div class="format-toolbar">
<button type="button" class="btn toolbar-btn" onclick="wrapSelection('{target_id}', '**', '**')" title="{bold_title}"><b>B</b></button>
<button type="button" class="btn toolbar-btn" onclick="wrapSelection('{target_id}', '*', '*')" title="{italic_title}"><i>I</i></button>
<button type="button" class="btn toolbar-btn" onclick="wrapSelection('{target_id}', '__', '__')" title="{underline_title}"><u>U</u></button>
<button type="button" class="btn toolbar-btn" onclick="wrapSelection('{target_id}', '~~', '~~')" title="{strike_title}"><s>S</s></button>
{list_buttons}
</div>"#,
        bold_title = t(lang, "Bold", "Tebal"),
        italic_title = t(lang, "Italic", "Miring"),
        underline_title = t(lang, "Underline", "Garis bawah"),
        strike_title = t(lang, "Strikethrough", "Coret"),
    )
}

/// Common IANA timezone names offered as a browser-native `<datalist>` dropdown next to the
/// timezone field, so most users can pick instead of typing the exact IANA name -- the field
/// stays a free-text input so any other valid IANA name still works.
const COMMON_TIMEZONES: &[&str] = &[
    "Asia/Jakarta",
    "Asia/Makassar",
    "Asia/Jayapura",
    "Asia/Singapore",
    "Asia/Kuala_Lumpur",
    "Asia/Bangkok",
    "Asia/Manila",
    "Asia/Tokyo",
    "Asia/Seoul",
    "Asia/Shanghai",
    "Asia/Hong_Kong",
    "Asia/Kolkata",
    "Asia/Dubai",
    "Europe/London",
    "Europe/Paris",
    "Europe/Berlin",
    "Europe/Moscow",
    "America/New_York",
    "America/Chicago",
    "America/Denver",
    "America/Los_Angeles",
    "America/Sao_Paulo",
    "Australia/Sydney",
    "Pacific/Auckland",
    "UTC",
];

/// A curated set of emoji shown as quick-pick buttons next to the event icon field, so most
/// users never have to type or copy-paste an emoji by hand (the text input stays editable for
/// anyone who wants a different one).
const ICON_CHOICES: &[&str] = &[
    "⭐", "🎉", "📅", "🔔", "⚔️", "🏆", "🎮", "📢", "🛡️", "🔥", "🌙", "☀️", "🗡️", "💰", "🎯", "🧭",
];

fn icon_picker_field(placeholder: &str) -> String {
    let buttons: String = ICON_CHOICES
        .iter()
        .map(|icon| {
            format!(
                r#"<button type="button" class="btn emoji-pick-btn" onclick="pickIcon('{icon}')">{icon}</button>"#
            )
        })
        .collect();
    format!(
        r#"<input type="text" id="event-icon" name="icon" maxlength="8" placeholder="{placeholder}">
<div class="emoji-picker">{buttons}</div>"#
    )
}

/// Renders the language multiselect used for the translation-languages setting: a dropdown
/// of LibreTranslate-supported codes plus the selections rendered as removable badge chips,
/// backed by a hidden input of the same `field_id` so the existing comma-separated form
/// parsing on the server stays unchanged.
fn language_badge_field(lang: Lang, field_id: &str, selected_codes: &[String]) -> String {
    let initial_items: Vec<(String, String)> = selected_codes
        .iter()
        .map(|c| (c.clone(), format!("{c} — {}", language_name(c))))
        .collect();
    let options: String = LANGUAGE_OPTIONS
        .iter()
        .map(|(code, name)| format!(r#"<option value="{code}">{code} — {name}</option>"#))
        .collect();

    format!(
        r#"<div class="badge-field">
<div id="{field_id}-list" class="badge-list"></div>
<input type="hidden" id="{field_id}-hidden" name="{field_id}">
<select onchange="if(this.value){{ addBadgeField('{field_id}', this.value, this.options[this.selectedIndex].text); this.value=''; }}">
<option value="">{placeholder}</option>
{options}
</select>
</div>
<script>initBadgeField('{field_id}', {initial_json});</script>"#,
        placeholder = t(lang, "(add a language)", "(tambah bahasa)"),
        initial_json = badge_items_json(&initial_items),
    )
}

/// Renders the reminder-minutes multiselect: a dropdown of common presets plus a free-entry
/// number input for any custom offset, both adding to the same badge-chip list, backed by a
/// hidden input of the same `field_id`.
fn reminder_badge_field(lang: Lang, field_id: &str, selected_minutes: &[i32]) -> String {
    let initial_items: Vec<(String, String)> = selected_minutes
        .iter()
        .map(|m| (m.to_string(), reminder_label(lang, *m as i64)))
        .collect();
    let preset_options: String = REMINDER_PRESETS
        .iter()
        .map(|m| {
            format!(
                r#"<option value="{m}">{}</option>"#,
                reminder_label(lang, *m)
            )
        })
        .collect();

    format!(
        r#"<div class="badge-field">
<div id="{field_id}-list" class="badge-list"></div>
<input type="hidden" id="{field_id}-hidden" name="{field_id}">
<div class="badge-add-row">
<select onchange="if(this.value){{ addBadgeField('{field_id}', this.value, this.options[this.selectedIndex].text); this.value=''; }}">
<option value="">{preset_placeholder}</option>
{preset_options}
</select>
<input type="number" id="{field_id}-custom" min="0" placeholder="{custom_placeholder}">
<button type="button" onclick="var inp=document.getElementById('{field_id}-custom'); var v=inp.value; if(v){{ addBadgeField('{field_id}', v, v + ' {minutes_suffix}'); inp.value=''; }}">{add_label}</button>
</div>
</div>
<script>initBadgeField('{field_id}', {initial_json});</script>"#,
        preset_placeholder = t(lang, "(add a preset)", "(tambah preset)"),
        custom_placeholder = t(lang, "custom minutes", "menit custom"),
        minutes_suffix = t(lang, "minute(s) before", "menit sebelumnya"),
        add_label = t(lang, "Add", "Tambah"),
        initial_json = badge_items_json(&initial_items),
    )
}

/// JSON-encodes a list of (value, label) badge entries for the inline `initBadgeField` call,
/// escaping only what's needed to sit safely inside a `<script>` block (JSON's own quoting
/// handles the rest; `</script>` inside a value is the one sequence that would otherwise
/// break out of the tag).
fn badge_items_json(items: &[(String, String)]) -> String {
    let body = items
        .iter()
        .map(|(value, label)| {
            format!(
                r#"{{"value":{},"label":{}}}"#,
                serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string()),
                serde_json::to_string(label).unwrap_or_else(|_| "\"\"".to_string()),
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("[{body}]").replace("</script", "<\\/script")
}

/// Renders the recurrence rule-builder for the event form: an "add row" (frequency, weekday
/// -- only shown when weekly, time) plus the accumulated rules as removable badge chips, all
/// backed by a hidden input holding a JSON array of `{frequency, weekday, time_minutes}`
/// objects (parsed server-side in `routes::parse_recurrence_rules`). An event can have zero
/// rules (does not repeat) or several (e.g. every Monday 10:00 AND every Thursday 15:00).
fn recurrence_rule_field(lang: Lang) -> String {
    let weekday_names = [
        t(lang, "Sunday", "Minggu"),
        t(lang, "Monday", "Senin"),
        t(lang, "Tuesday", "Selasa"),
        t(lang, "Wednesday", "Rabu"),
        t(lang, "Thursday", "Kamis"),
        t(lang, "Friday", "Jumat"),
        t(lang, "Saturday", "Sabtu"),
    ];
    let weekday_options: String = weekday_names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let selected = if i == 1 { " selected" } else { "" };
            format!(r#"<option value="{i}"{selected}>{name}</option>"#)
        })
        .collect();
    let weekday_json = weekday_names
        .iter()
        .map(|n| serde_json::to_string(n).unwrap_or_else(|_| "\"\"".to_string()))
        .collect::<Vec<_>>()
        .join(",");
    let day_options: String = (1..=31)
        .map(|d| format!(r#"<option value="{d}">{d}</option>"#))
        .collect();

    let freq_none = t(
        lang,
        "Does not repeat (one-time)",
        "Tidak berulang (sekali tayang)",
    );
    let freq_daily = t(lang, "Daily", "Harian");
    let freq_weekly = t(lang, "Weekly", "Mingguan");
    let freq_monthly = t(lang, "Monthly", "Bulanan");
    let labels_json = format!(
        r#"{{"freq":{{"daily":{},"weekly":{},"monthly":{}}},"weekday":[{weekday_json}]}}"#,
        serde_json::to_string(freq_daily).unwrap_or_else(|_| "\"\"".to_string()),
        serde_json::to_string(freq_weekly).unwrap_or_else(|_| "\"\"".to_string()),
        serde_json::to_string(freq_monthly).unwrap_or_else(|_| "\"\"".to_string()),
    );

    format!(
        r#"<div class="badge-field">
<div id="recurrence_rules-list" class="badge-list"></div>
<input type="hidden" id="recurrence_rules-hidden" name="recurrence_rules">
<div class="badge-add-row">
<select id="recurrence_rules-freq" onchange="toggleRecurrenceFields()">
<option value="none" selected>{freq_none}</option>
<option value="daily">{freq_daily}</option>
<option value="weekly">{freq_weekly}</option>
<option value="monthly">{freq_monthly}</option>
</select>
<select id="recurrence_rules-weekday">
{weekday_options}
</select>
<select id="recurrence_rules-day">
{day_options}
</select>
<input type="time" id="recurrence_rules-time" value="09:00">
<button type="button" id="recurrence_rules-add-btn" onclick="addRecurrenceRule()">{add_label}</button>
</div>
</div>
<script>initRecurrenceRules([], {labels_json});</script>"#,
        add_label = t(lang, "Add", "Tambah"),
    )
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
async function startLogin() {
  // Prefer a login scoped to the last signed-in user on this device/browser (an explicit,
  // non-empty allowCredentials list): some authenticators/extensions -- observed with the
  // Bitwarden browser extension -- fail to resolve a resident credential when asked with no
  // allowCredentials at all, even though it's registered correctly. Fall back to the fully
  // discoverable/usernameless flow when there's no such hint yet, or the hint is stale (the
  // passkey was removed, or this is a different device).
  var knownUserId = null;
  try { knownUserId = localStorage.getItem('passkey_user_id'); } catch (e) {}
  if (knownUserId) {
    var knownResp = await fetch('/webauthn/login/start-known', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ discord_user_id: knownUserId })
    });
    if (knownResp.ok) return knownResp.json();
  }
  var discoverableResp = await fetch('/webauthn/login/start', { method: 'POST' });
  if (!discoverableResp.ok) throw new Error('start-failed');
  return discoverableResp.json();
}
async function loginWithPasskey(silent) {
  var statusEl = document.getElementById('passkey-status');
  var reveal = document.getElementById('discord-login-reveal');
  if (!silent) statusEl.textContent = '...';
  try {
    var data = await startLogin();
    var pk = data.publicKey;
    pk.challenge = b64urlToBytes(pk.challenge);
    if (pk.allowCredentials) {
      pk.allowCredentials = pk.allowCredentials.map(function (c) {
        return Object.assign({}, c, { id: b64urlToBytes(c.id) });
      });
    }
    // The initial check on page load must stay truly silent -- 'optional' mediation still
    // shows the browser/extension's native picker UI immediately if it has to, which is why
    // this used to pop up a passkey dialog unprompted on every visit to the login page.
    var cred = await navigator.credentials.get({ publicKey: pk, mediation: silent ? 'silent' : 'optional' });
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
    var result = await finishResp.json();
    try { if (result.discord_user_id) localStorage.setItem('passkey_user_id', result.discord_user_id); } catch (e) {}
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
.guild-header h1{{margin:0}}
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
td button, td .btn{{margin-top:0}}
.icon-btn{{padding:.4rem .6rem;font-size:.85rem;line-height:1;min-width:2.3rem;justify-content:center}}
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
.badge-field{{margin-top:.4rem}}
.badge-list{{display:flex;flex-wrap:wrap;gap:.4rem;margin-bottom:.5rem}}
.badge-list:empty{{margin-bottom:0}}
.badge-chip{{display:inline-flex;align-items:center;gap:.35rem;background:rgba(122,197,90,.14);border:1px solid rgba(122,197,90,.4);color:var(--text);border-radius:999px;padding:.25rem .4rem .25rem .7rem;font-family:var(--mono);font-size:.78rem}}
.badge-chip button{{all:unset;cursor:pointer;color:var(--muted);font-size:.95rem;line-height:1;padding:0 .2rem}}
.badge-chip button:hover{{color:#ff8a3d}}
.badge-add-row{{display:flex;gap:.5rem;align-items:stretch}}
.badge-add-row select, .badge-add-row input{{margin-top:0;flex:1}}
.badge-add-row button{{margin-top:0;white-space:nowrap}}
.form-grid{{display:grid;grid-template-columns:1fr 1fr;column-gap:1.2rem}}
.form-grid .field-wide{{grid-column:1 / -1}}
@media (max-width: 560px){{.form-grid{{grid-template-columns:1fr}}}}
.format-toolbar{{display:flex;gap:.3rem;margin-top:.5rem;flex-wrap:wrap}}
.format-toolbar.toolbar-spacer{{visibility:hidden}}
.toolbar-btn{{margin-top:0;padding:.25rem .55rem;font-size:.78rem;line-height:1;min-width:1.9rem;text-align:center}}
.emoji-picker{{display:flex;gap:.3rem;flex-wrap:wrap;margin-top:.5rem}}
.emoji-pick-btn{{margin-top:0;padding:.25rem .45rem;font-size:1rem;line-height:1;min-width:2.1rem;text-align:center}}
.form-grid > button{{align-self:end;margin-top:0}}
</style>
<script>
function toggleFit(id, btn) {{
  var el = document.getElementById(id);
  var willOpen = !el.classList.contains('open');
  var group = btn.closest('.guild-actions') || document;
  group.querySelectorAll('.toggle-btn').forEach(function (b) {{
    if (b === btn) return;
    var otherId = b.getAttribute('data-target');
    var other = otherId ? document.getElementById(otherId) : null;
    if (other) other.classList.remove('open');
    b.setAttribute('aria-expanded', 'false');
  }});
  el.classList.toggle('open', willOpen);
  btn.setAttribute('aria-expanded', willOpen ? 'true' : 'false');
}}
var badgeFields = {{}};
function initBadgeField(id, initial) {{
  badgeFields[id] = initial.slice();
  renderBadgeField(id);
}}
function renderBadgeField(id) {{
  var list = document.getElementById(id + '-list');
  var hidden = document.getElementById(id + '-hidden');
  var items = badgeFields[id];
  list.innerHTML = items.map(function (it) {{
    return '<span class="badge-chip">' + escapeHtml(it.label) +
      '<button type="button" onclick="removeBadgeField(\'' + id + '\',\'' + it.value.replace(/'/g, "\\'") + '\')" aria-label="Remove">&times;</button></span>';
  }}).join('');
  hidden.value = items.map(function (it) {{ return it.value; }}).join(',');
}}
function addBadgeField(id, value, label) {{
  value = (value || '').trim();
  if (!value) return;
  var items = badgeFields[id];
  if (items.some(function (it) {{ return it.value === value; }})) return;
  items.push({{ value: value, label: label || value }});
  renderBadgeField(id);
}}
function removeBadgeField(id, value) {{
  badgeFields[id] = badgeFields[id].filter(function (it) {{ return it.value !== value; }});
  renderBadgeField(id);
}}
function escapeHtml(s) {{
  return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}}
function wrapSelection(id, before, after) {{
  var el = document.getElementById(id);
  var start = el.selectionStart, end = el.selectionEnd;
  var val = el.value;
  var selected = val.slice(start, end);
  var inserted = before + selected + after;
  el.value = val.slice(0, start) + inserted + val.slice(end);
  el.focus();
  var cursor = selected ? start + inserted.length : start + before.length;
  el.setSelectionRange(cursor, cursor);
}}
function applyListPrefix(id, ordered) {{
  var el = document.getElementById(id);
  var start = el.selectionStart, end = el.selectionEnd;
  var val = el.value;
  var lineStart = val.lastIndexOf('\n', start - 1) + 1;
  var lineEnd = val.indexOf('\n', end);
  if (lineEnd === -1) lineEnd = val.length;
  var n = 1;
  var newBlock = val.slice(lineStart, lineEnd).split('\n').map(function (line) {{
    return (ordered ? (n++) + '. ' : '- ') + line;
  }}).join('\n');
  el.value = val.slice(0, lineStart) + newBlock + val.slice(lineEnd);
  el.focus();
  var cursor = lineStart + newBlock.length;
  el.setSelectionRange(cursor, cursor);
}}
var recurrenceRules = [];
var recurrenceLabels = {{ freq: {{}}, weekday: [] }};
function initRecurrenceRules(initial, labels) {{
  recurrenceRules = initial.slice();
  recurrenceLabels = labels;
  renderRecurrenceRules();
  toggleRecurrenceFields();
}}
function toggleRecurrenceFields() {{
  var freq = document.getElementById('recurrence_rules-freq').value;
  document.getElementById('recurrence_rules-weekday').style.display = freq === 'weekly' ? '' : 'none';
  document.getElementById('recurrence_rules-day').style.display = freq === 'monthly' ? '' : 'none';
  var showTime = freq !== 'none';
  document.getElementById('recurrence_rules-time').style.display = showTime ? '' : 'none';
  document.getElementById('recurrence_rules-add-btn').style.display = showTime ? '' : 'none';
}}
function recurrenceRuleLabel(rule) {{
  var h = String(Math.floor(rule.time_minutes / 60)).padStart(2, '0');
  var m = String(rule.time_minutes % 60).padStart(2, '0');
  var freqLabel = recurrenceLabels.freq[rule.frequency] || rule.frequency;
  if (rule.frequency === 'weekly') {{
    var dayLabel = recurrenceLabels.weekday[rule.weekday] || '';
    return freqLabel + ' · ' + dayLabel + ' · ' + h + ':' + m;
  }}
  if (rule.frequency === 'monthly') {{
    return freqLabel + ' · ' + rule.day_of_month + ' · ' + h + ':' + m;
  }}
  return freqLabel + ' · ' + h + ':' + m;
}}
function renderRecurrenceRules() {{
  var list = document.getElementById('recurrence_rules-list');
  var hidden = document.getElementById('recurrence_rules-hidden');
  if (!list || !hidden) return;
  list.innerHTML = recurrenceRules.map(function (rule, idx) {{
    return '<span class="badge-chip">' + escapeHtml(recurrenceRuleLabel(rule)) +
      '<button type="button" onclick="removeRecurrenceRule(' + idx + ')" aria-label="Remove">&times;</button></span>';
  }}).join('');
  hidden.value = recurrenceRules.length ? JSON.stringify(recurrenceRules) : '';
}}
function addRecurrenceRule() {{
  var freq = document.getElementById('recurrence_rules-freq').value;
  if (freq === 'none') return;
  var timeVal = document.getElementById('recurrence_rules-time').value;
  if (!timeVal) return;
  var parts = timeVal.split(':');
  var timeMinutes = parseInt(parts[0], 10) * 60 + parseInt(parts[1], 10);
  var weekday = null;
  var dayOfMonth = null;
  if (freq === 'weekly') {{
    weekday = parseInt(document.getElementById('recurrence_rules-weekday').value, 10);
  }} else if (freq === 'monthly') {{
    dayOfMonth = parseInt(document.getElementById('recurrence_rules-day').value, 10);
  }}
  recurrenceRules.push({{ frequency: freq, weekday: weekday, day_of_month: dayOfMonth, time_minutes: timeMinutes }});
  renderRecurrenceRules();
}}
function removeRecurrenceRule(idx) {{
  recurrenceRules.splice(idx, 1);
  renderRecurrenceRules();
}}
function pickIcon(value) {{
  var el = document.getElementById('event-icon');
  if (el) el.value = value;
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

pub fn page_passkey_setup(
    lang: Lang,
    user_id: u64,
    creds: &[db::models::WebauthnCredentialRow],
) -> String {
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
<button class="danger icon-btn" type="submit" title="{delete_label}" aria-label="{delete_label}">&times;</button>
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
<script>{js}</script>
<script>try {{ localStorage.setItem('passkey_user_id', '{user_id}'); }} catch (e) {{}}</script>"#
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
                    r#"<form method="post" action="/admin/approvals/{}/revoke" style="margin:0"><button class="danger icon-btn" type="submit" title="{revoke_label}" aria-label="{revoke_label}">&times;</button></form>"#,
                    a.discord_user_id
                )
            } else {
                format!(
                    r#"<form method="post" action="/admin/approvals/{}/approve" style="margin:0"><button class="icon-btn" type="submit" title="{approve_label}" aria-label="{approve_label}">&check;</button></form>"#,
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
    user_id: u64,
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
<td><a href="/guild/{}" class="btn btn-sm icon-btn" title="{manage_label}" aria-label="{manage_label}">&rarr;</a></td>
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
    // Only show the header's "Passkey" link once the banner CTA above isn't already offering
    // the same /passkey/setup destination -- avoids showing two buttons for the same action.
    let passkey_header_link = if has_passkey {
        format!(
            r#"<a href="/passkey/setup" class="btn btn-sm">{}</a>"#,
            t(lang, "Passkey", "Passkey")
        )
    } else {
        String::new()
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
{passkey_header_link}
{admin_link}
</div>
</div>
<h2>{}</h2>
{rows}
</div>
<script>try {{ localStorage.setItem('passkey_user_id', '{user_id}'); }} catch (e) {{}}</script>"#,
            t(lang, "Hello,", "Halo,"),
            esc(username),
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
    collaborators: &[GuildCollaborator],
    can_manage_collaborators: bool,
) -> String {
    let icon_html = guild_icon_html(guild_id, guild_name, guild_icon, 40);
    let announce_selected = config.and_then(|c| c.announce_channel_id);
    let role_selected = config.and_then(|c| c.mention_role_id);
    let timezone = config
        .map(|c| c.timezone.clone())
        .unwrap_or_else(|| "Asia/Jakarta".to_string());
    let timezone_options: String = COMMON_TIMEZONES
        .iter()
        .map(|tz| format!(r#"<option value="{tz}">"#))
        .collect();
    let reminder_minutes: Vec<i32> = config
        .map(|c| c.default_reminder_minutes.clone())
        .unwrap_or_else(|| db::time::DEFAULT_REMINDER_MINUTES.to_vec());
    let translate_language_codes: Vec<String> = config
        .map(|c| c.translate_languages.clone())
        .unwrap_or_default();
    let reminders_field = reminder_badge_field(lang, "default_reminder_minutes", &reminder_minutes);
    let translate_field =
        language_badge_field(lang, "translate_languages", &translate_language_codes);
    let title_toolbar = format_toolbar(lang, "event-title", false);
    let description_toolbar = format_toolbar(lang, "event-description", true);
    let recurrence_field = recurrence_rule_field(lang);
    let icon_field = icon_picker_field("⭐");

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
<button class="danger icon-btn" type="submit" title="{cancel_label}" aria-label="{cancel_label}">&times;</button>
</form>
</td>
</tr>"#,
                    esc(&event.display_title()),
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

    let remove_collaborator_label = t(lang, "Remove", "Hapus");
    let collaborator_rows = if collaborators.is_empty() {
        format!(
            r#"<tr><td colspan="3" class="muted">{}</td></tr>"#,
            t(lang, "No collaborators yet.", "Belum ada collaborator.")
        )
    } else {
        collaborators
            .iter()
            .map(|c| {
                let remove_btn = if can_manage_collaborators {
                    format!(
                        r#"<form method="post" action="/guild/{guild_id}/collaborators/{}/delete" style="margin:0">
<button class="danger icon-btn" type="submit" title="{remove_collaborator_label}" aria-label="{remove_collaborator_label}">&times;</button>
</form>"#,
                        c.discord_user_id
                    )
                } else {
                    String::new()
                };
                format!(
                    r#"<tr>
<td class="mono">{}</td>
<td class="mono muted">{}</td>
<td>{remove_btn}</td>
</tr>"#,
                    c.discord_user_id, c.added_by_discord_user_id,
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let add_collaborator_form = if can_manage_collaborators {
        format!(
            r#"<form method="post" action="/guild/{guild_id}/collaborators" class="form-grid" style="margin-top:0.75rem">
<div class="field">
<label>{}</label>
<input type="text" name="discord_user_id" placeholder="123456789012345678" required>
</div>
<button type="submit">{}</button>
</form>"#,
            t(
                lang,
                "Add collaborator (Discord user ID)",
                "Tambah collaborator (Discord user ID)"
            ),
            t(lang, "Add", "Tambah"),
        )
    } else {
        String::new()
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
<button type="button" class="btn toggle-btn" data-target="settings-panel" aria-expanded="false" onclick="toggleFit('settings-panel', this)">&gt;_ {settings_heading}</button>
<button type="button" class="btn toggle-btn" data-target="event-panel" aria-expanded="false" onclick="toggleFit('event-panel', this)">&gt;_ {new_event_heading}</button>
<button type="button" class="btn toggle-btn" data-target="collab-panel" aria-expanded="false" onclick="toggleFit('collab-panel', this)">&gt;_ {collaborators_heading}</button>
<form method="post" action="/guild/{guild_id}/digest" style="display:inline;margin:0" onsubmit="return confirm('{confirm_digest}');">
<button type="submit" class="btn">{digest_btn_label}</button>
</form>
</div>
</div>
<div id="settings-panel" class="collapsible">
<form method="post" action="/guild/{guild_id}/config" onsubmit="if(document.getElementById('default_reminder_minutes-hidden').value.trim()===''){{ alert('{reminders_required_msg}'); return false; }} return true;">
<div class="form-grid">
<div class="field">
<label>{announce_label}</label>
<select name="announce_channel_id" required>
<option value="">{choose_channel}</option>
{channel_options}
</select>
</div>
<div class="field">
<label>{role_label}</label>
<select name="mention_role_id">
{role_options}
</select>
</div>
<div class="field">
<label>{timezone_label}</label>
<input type="text" name="timezone" value="{timezone_esc}" list="timezone-options" required>
<datalist id="timezone-options">{timezone_options}</datalist>
</div>
<div class="field field-wide">
<label>{reminders_label}</label>
{reminders_field}
</div>
<div class="field field-wide">
<label>{translate_label}</label>
{translate_field}
</div>
</div>
<button type="submit">{save_settings}</button>
</form>
</div>

<div id="event-panel" class="collapsible">
<form method="post" action="/guild/{guild_id}/events">
<div class="form-grid">
<div class="field">
<label>{title_label}</label>
{title_toolbar}
<input type="text" id="event-title" name="title" required>
</div>
<div class="field">
<label>{start_time_label}</label>
<div class="format-toolbar toolbar-spacer" aria-hidden="true"><button type="button" class="btn toolbar-btn" tabindex="-1">&nbsp;</button></div>
<input type="datetime-local" name="start_time" required>
</div>
<div class="field">
<label>{max_participants_label}</label>
<input type="number" name="max_participants" min="1">
</div>
<div class="field">
<label>{icon_label}</label>
{icon_field}
</div>
<div class="field field-wide">
<label>{recurrence_label}</label>
{recurrence_field}
</div>
<div class="field field-wide">
<label>{description_label}</label>
{description_toolbar}
<textarea id="event-description" name="description" rows="3"></textarea>
</div>
</div>
<button type="submit">{create_event}</button>
</form>
</div>

<div id="collab-panel" class="collapsible">
<table>
<tr><th>{col_user_id}</th><th>{col_added_by}</th><th></th></tr>
{collaborator_rows}
</table>
{add_collaborator_form}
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
            collaborators_heading = t(lang, "Collaborators", "Collaborator"),
            confirm_digest = t(
                lang,
                "Post this week's event schedule to the announcement channel now?",
                "Kirim jadwal event minggu ini ke channel pengumuman sekarang?",
            ),
            digest_btn_label = t(lang, "Post Weekly Digest", "Kirim Digest Mingguan"),
            col_user_id = t(lang, "Discord User ID", "Discord User ID"),
            col_added_by = t(lang, "Added By", "Ditambahkan Oleh"),
            announce_label = t(lang, "Announcement Channel", "Channel Pengumuman"),
            choose_channel = t(lang, "(choose a channel)", "(pilih channel)"),
            channel_options = select_options(channels, announce_selected),
            role_label = t(
                lang,
                "Role to mention (optional)",
                "Role yang di-mention (opsional)"
            ),
            timezone_label = t(
                lang,
                "Timezone (IANA name, e.g. Asia/Jakarta)",
                "Timezone (nama IANA, contoh: Asia/Jakarta)"
            ),
            timezone_esc = esc(&timezone),
            reminders_label = t(lang, "Default reminders", "Reminder default"),
            reminders_required_msg = t(
                lang,
                "Add at least one reminder.",
                "Tambahkan minimal satu reminder.",
            ),
            translate_label = t(
                lang,
                "Announcement translation languages (leave empty if not needed)",
                "Bahasa terjemahan pengumuman (kosongkan jika tidak perlu)",
            ),
            save_settings = t(lang, "Save Settings", "Simpan Pengaturan"),
            new_event_heading = t(lang, "Create New Event", "Buat Event Baru"),
            title_label = t(lang, "Title", "Judul"),
            description_label = t(lang, "Description", "Deskripsi"),
            start_time_label = t(
                lang,
                "Start time (server timezone above)",
                "Waktu Mulai (sesuai timezone server di atas)",
            ),
            recurrence_label = t(
                lang,
                "Recurrence rules (optional, add one or more)",
                "Aturan berulang (opsional, bisa lebih dari satu)"
            ),
            max_participants_label = t(
                lang,
                "Max participants (optional)",
                "Maksimal peserta (opsional)"
            ),
            icon_label = t(lang, "Icon/emoji (optional)", "Ikon/emoji (opsional)"),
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
