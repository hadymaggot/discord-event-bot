use axum::http::{HeaderMap, HeaderValue};
use chrono::{DateTime, Utc};
use rand::RngCore;

pub const SESSION_COOKIE: &str = "ebot_session";

#[derive(Clone, Debug)]
pub struct ManagedGuild {
    pub id: u64,
    pub name: String,
    pub icon: Option<String>,
    pub owner: bool,
    pub member_count: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub user_id: u64,
    pub username: String,
    /// Guild list captured at login -- used for display only (the home page list).
    /// Authorization decisions for every write action MUST re-verify via
    /// `routes::verify_guild_access` instead of relying on this cached list, so that a
    /// revoked admin permission on Discord takes effect immediately instead of waiting
    /// for the session to expire.
    pub managed_guilds: Vec<ManagedGuild>,
    /// The user's OAuth2 access token, kept in server memory (not in the cookie) so it
    /// can be used for the re-verification above.
    pub access_token: String,
    pub expires_at: DateTime<Utc>,
}

/// Random 32-byte (hex) session token, stored as the key in the server-side session
/// store. The cookie itself holds no data, just this opaque token -- secure without
/// needing to sign or encrypt the cookie separately.
pub fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Generic cookie parser (used for both the session and the EN/ID language choice).
pub fn extract_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(axum::http::header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let part = part.trim();
        if let Some((k, v)) = part.split_once('=') {
            if k == name {
                return Some(v.to_string());
            }
        }
    }
    None
}

pub fn extract_session_token(headers: &HeaderMap) -> Option<String> {
    extract_cookie(headers, SESSION_COOKIE)
}

/// `secure` must be true in production (accessed over HTTPS/Cloudflare Tunnel) so the
/// session cookie is never sent over plain HTTP. Can be turned off via the
/// `COOKIE_SECURE=false` env var, only for local testing without TLS.
pub fn session_cookie_header(token: &str, secure: bool) -> HeaderValue {
    let secure_attr = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age=86400{secure_attr}"
    ))
    .expect("header value valid")
}

pub fn clear_cookie_header(secure: bool) -> HeaderValue {
    let secure_attr = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}=; Path=/; HttpOnly; Max-Age=0{secure_attr}"
    ))
    .expect("header value valid")
}

/// Deterministic mapping between a Discord user id (u64) and the `Uuid` that
/// `webauthn-rs` requires as a user handle, so no separate lookup table is needed: the
/// discord id's 8 bytes go into the first half of the UUID, the rest stays zero.
pub fn uuid_from_discord_id(discord_user_id: u64) -> uuid::Uuid {
    let mut bytes = [0u8; 16];
    bytes[0..8].copy_from_slice(&discord_user_id.to_be_bytes());
    uuid::Uuid::from_bytes(bytes)
}

pub fn discord_id_from_uuid(id: uuid::Uuid) -> u64 {
    let bytes = id.into_bytes();
    let mut arr = [0u8; 8];
    arr.copy_from_slice(&bytes[0..8]);
    u64::from_be_bytes(arr)
}
