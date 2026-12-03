use std::collections::HashSet;

use serde::Deserialize;

const API_BASE: &str = "https://discord.com/api/v10";

pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: String,
}

fn parse_token_response(value: serde_json::Value) -> anyhow::Result<TokenResponse> {
    let access_token = value["access_token"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("respons token Discord tidak berisi access_token"))?
        .to_string();
    let refresh_token = value["refresh_token"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("respons token Discord tidak berisi refresh_token"))?
        .to_string();
    Ok(TokenResponse {
        access_token,
        refresh_token,
    })
}

pub async fn exchange_code(
    http: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
    redirect_uri: &str,
    code: &str,
) -> anyhow::Result<TokenResponse> {
    let params = [
        ("client_id", client_id),
        ("client_secret", client_secret),
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect_uri),
    ];

    let value: serde_json::Value = http
        .post(format!("{API_BASE}/oauth2/token"))
        .form(&params)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    parse_token_response(value)
}

/// Mints a fresh access token from a stored refresh token -- needed for a passkey-only
/// login, which never goes through the Discord OAuth authorize/callback flow and so has no
/// access token of its own. Discord rotates the refresh token on every use, so the caller
/// MUST persist the new one returned here (the old one stops working).
pub async fn refresh_access_token(
    http: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
) -> anyhow::Result<TokenResponse> {
    let params = [
        ("client_id", client_id),
        ("client_secret", client_secret),
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
    ];

    let value: serde_json::Value = http
        .post(format!("{API_BASE}/oauth2/token"))
        .form(&params)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    parse_token_response(value)
}

pub async fn fetch_current_user(
    http: &reqwest::Client,
    access_token: &str,
) -> anyhow::Result<(u64, String)> {
    let value: serde_json::Value = http
        .get(format!("{API_BASE}/users/@me"))
        .bearer_auth(access_token)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let id: u64 = value["id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("field id tidak ada"))?
        .parse()?;
    let username = value["username"].as_str().unwrap_or("Pengguna").to_string();
    Ok((id, username))
}

#[derive(Debug, Deserialize)]
struct RawUserGuild {
    id: String,
    name: String,
    icon: Option<String>,
    owner: bool,
    permissions: String,
    approximate_member_count: Option<u64>,
}

const PERMISSION_ADMINISTRATOR: u64 = 0x8;
const PERMISSION_MANAGE_GUILD: u64 = 0x20;

fn can_manage(permissions: &str) -> bool {
    let bits: u64 = permissions.parse().unwrap_or(0);
    bits & PERMISSION_ADMINISTRATOR != 0 || bits & PERMISSION_MANAGE_GUILD != 0
}

/// Guilds this user is allowed to manage via the dashboard: they have Manage
/// Server/Administrator rights there, AND the bot is already installed in it.
pub async fn fetch_manageable_guilds(
    http: &reqwest::Client,
    access_token: &str,
    bot_token: &str,
) -> anyhow::Result<Vec<crate::auth::ManagedGuild>> {
    // with_counts=true menambahkan approximate_member_count di response, tanpa request tambahan.
    let user_guilds: Vec<RawUserGuild> = http
        .get(format!("{API_BASE}/users/@me/guilds?with_counts=true"))
        .bearer_auth(access_token)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let bot_guild_ids = fetch_bot_guild_ids(http, bot_token).await?;

    Ok(user_guilds
        .into_iter()
        .filter(|g| can_manage(&g.permissions))
        .filter_map(|g| {
            let id: u64 = g.id.parse().ok()?;
            if bot_guild_ids.contains(&id) {
                Some(crate::auth::ManagedGuild {
                    id,
                    name: g.name,
                    icon: g.icon,
                    owner: g.owner,
                    member_count: g.approximate_member_count,
                })
            } else {
                None
            }
        })
        .collect())
}

/// Every guild the bot is installed in, with name/icon/member count -- used for the dashboard
/// owner's "all guilds" view, which (unlike `fetch_manageable_guilds`) is NOT scoped to the
/// viewer's own Discord permissions. Only ever called for a session already confirmed to be the
/// owner (see `routes::is_owner`); never exposed to a non-owner admin.
pub async fn fetch_all_bot_guilds(
    http: &reqwest::Client,
    bot_token: &str,
) -> anyhow::Result<Vec<crate::auth::ManagedGuild>> {
    let guilds: Vec<RawUserGuild> = http
        .get(format!("{API_BASE}/users/@me/guilds?with_counts=true"))
        .header("Authorization", format!("Bot {bot_token}"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    Ok(guilds
        .into_iter()
        .filter_map(|g| {
            let id: u64 = g.id.parse().ok()?;
            Some(crate::auth::ManagedGuild {
                id,
                name: g.name,
                icon: g.icon,
                owner: false,
                member_count: g.approximate_member_count,
            })
        })
        .collect())
}

#[derive(Debug, Deserialize)]
struct RawGuildRef {
    id: String,
}

async fn fetch_bot_guild_ids(
    http: &reqwest::Client,
    bot_token: &str,
) -> anyhow::Result<HashSet<u64>> {
    let guilds: Vec<RawGuildRef> = http
        .get(format!("{API_BASE}/users/@me/guilds"))
        .header("Authorization", format!("Bot {bot_token}"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    Ok(guilds
        .into_iter()
        .filter_map(|g| g.id.parse().ok())
        .collect())
}

#[derive(Debug, Deserialize)]
struct RawChannel {
    id: String,
    name: Option<String>,
    #[serde(rename = "type")]
    kind: i32,
}

/// Text channels (type 0) in the guild, used to populate the "announcement channel" dropdown.
pub async fn fetch_text_channels(
    http: &reqwest::Client,
    bot_token: &str,
    guild_id: u64,
) -> anyhow::Result<Vec<(u64, String)>> {
    let channels: Vec<RawChannel> = http
        .get(format!("{API_BASE}/guilds/{guild_id}/channels"))
        .header("Authorization", format!("Bot {bot_token}"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    Ok(channels
        .into_iter()
        .filter(|c| c.kind == 0)
        .filter_map(|c| Some((c.id.parse().ok()?, c.name.unwrap_or_default())))
        .collect())
}

#[derive(Debug, Deserialize)]
struct RawRole {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct RawGuild {
    name: String,
    icon: Option<String>,
    approximate_member_count: Option<u64>,
}

/// Fetches a single guild's name/icon/member count via the bot token -- used for a guild a
/// collaborator was granted access to but can't see via their own Discord OAuth token (e.g.
/// they aren't a member of that guild themselves, or lack Manage Server/Administrator there).
pub async fn fetch_guild_info(
    http: &reqwest::Client,
    bot_token: &str,
    guild_id: u64,
) -> anyhow::Result<crate::auth::ManagedGuild> {
    let g: RawGuild = http
        .get(format!("{API_BASE}/guilds/{guild_id}?with_counts=true"))
        .header("Authorization", format!("Bot {bot_token}"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    Ok(crate::auth::ManagedGuild {
        id: guild_id,
        name: g.name,
        icon: g.icon,
        owner: false,
        member_count: g.approximate_member_count,
    })
}

/// Posts the event announcement message (embed + RSVP buttons) via the REST API directly
/// with the bot token. Used when an event is created from the web dashboard (this process
/// has no gateway connection). The button custom_id format ("rsvp:{event_id}:{status}")
/// must match what the `bot` process uses, so clicks are handled correctly by its gateway
/// handler.
pub async fn post_event_announcement(
    http: &reqwest::Client,
    bot_token: &str,
    channel_id: i64,
    event: &db::models::Event,
) -> anyhow::Result<i64> {
    let unix = event.start_time_utc.timestamp();
    let custom = |status: &str| format!("rsvp:{}:{status}", event.id);

    let body = serde_json::json!({
        // `allowed_mentions` is explicitly empty: the title/description come from dashboard
        // user input, so don't let Discord parse @everyone/@here/role mentions out of them.
        "allowed_mentions": { "parse": [] },
        "embeds": [{
            "title": event.display_title(),
            "description": event.description,
            "color": 0x5865F2,
            "fields": [
                {"name": "Waktu Mulai", "value": format!("<t:{unix}:F> (<t:{unix}:R>)"), "inline": false},
                {"name": "RSVP", "value": "Hadir: 0  •  Mungkin: 0  •  Tidak Hadir: 0", "inline": false}
            ]
        }],
        "components": [{
            "type": 1,
            "components": [
                {"type": 2, "style": 3, "label": "Hadir", "custom_id": custom("yes")},
                {"type": 2, "style": 2, "label": "Mungkin", "custom_id": custom("maybe")},
                {"type": 2, "style": 4, "label": "Tidak Hadir", "custom_id": custom("no")}
            ]
        }]
    });

    let resp: serde_json::Value = http
        .post(format!("{API_BASE}/channels/{channel_id}/messages"))
        .header("Authorization", format!("Bot {bot_token}"))
        .json(&body)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let id_str = resp["id"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("respons tanpa id pesan"))?;
    Ok(id_str.parse()?)
}

/// Posts a plain (non-embed) message to a channel, e.g. the weekly digest. If `mention_role_id`
/// is set, that one role is allowed to actually ping (via `allowed_mentions.roles`); every other
/// mention in `content` (including @everyone/@here, or any role/user id typed into an event's
/// title) is suppressed, since `content` is assembled from admin-entered event titles/icons.
pub async fn post_channel_message(
    http: &reqwest::Client,
    bot_token: &str,
    channel_id: i64,
    content: &str,
    mention_role_id: Option<i64>,
) -> anyhow::Result<()> {
    let allowed_roles: Vec<String> = mention_role_id
        .map(|id| vec![id.to_string()])
        .unwrap_or_default();
    http.post(format!("{API_BASE}/channels/{channel_id}/messages"))
        .header("Authorization", format!("Bot {bot_token}"))
        .json(&serde_json::json!({
            "content": content,
            "allowed_mentions": { "parse": [], "roles": allowed_roles },
        }))
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

/// Sends a Discord DM to a user via the bot. Used for approval-flow notifications (a new
/// access request for the owner, an approval notice for the requester) so neither side has
/// to keep polling the dashboard to find out what happened.
pub async fn send_dm(
    http: &reqwest::Client,
    bot_token: &str,
    user_id: u64,
    content: &str,
) -> anyhow::Result<()> {
    #[derive(Deserialize)]
    struct DmChannel {
        id: String,
    }

    let channel: DmChannel = http
        .post(format!("{API_BASE}/users/@me/channels"))
        .header("Authorization", format!("Bot {bot_token}"))
        .json(&serde_json::json!({ "recipient_id": user_id.to_string() }))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    http.post(format!("{API_BASE}/channels/{}/messages", channel.id))
        .header("Authorization", format!("Bot {bot_token}"))
        .json(&serde_json::json!({ "content": content }))
        .send()
        .await?
        .error_for_status()?;

    Ok(())
}

pub async fn fetch_roles(
    http: &reqwest::Client,
    bot_token: &str,
    guild_id: u64,
) -> anyhow::Result<Vec<(u64, String)>> {
    let roles: Vec<RawRole> = http
        .get(format!("{API_BASE}/guilds/{guild_id}/roles"))
        .header("Authorization", format!("Bot {bot_token}"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    Ok(roles
        .into_iter()
        .filter_map(|r| Some((r.id.parse().ok()?, r.name)))
        .collect())
}
