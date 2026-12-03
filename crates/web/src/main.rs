mod auth;
mod digest;
mod discord_api;
mod i18n;
mod passkey;
mod routes;
mod templates;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use chrono::Utc;
use tokio::sync::RwLock;
use webauthn_rs::prelude::{PasskeyRegistration, Url, Webauthn};
use webauthn_rs::WebauthnBuilder;

pub use auth::Session;
pub use passkey::AuthCeremonyState;

pub struct AppConfig {
    pub discord_client_id: String,
    pub discord_client_secret: String,
    pub discord_bot_token: String,
    pub web_base_url: String,
    /// Must be true in production (HTTPS via Cloudflare Tunnel) so the session cookie is
    /// never sent over plain HTTP. Set `COOKIE_SECURE=false` only for local dev without TLS.
    pub cookie_secure: bool,
    /// Discord user id of the dashboard owner. Auto-approved on first login; the only
    /// account that can approve/revoke other admins from `/admin/approvals`.
    pub owner_discord_id: u64,
}

#[derive(Clone)]
pub struct AppState {
    pub pool: sqlx::PgPool,
    pub http: reqwest::Client,
    pub sessions: Arc<RwLock<HashMap<String, Session>>>,
    /// Short-lived cache of each session's live "manageable guilds" lookup, keyed by session
    /// token. Discord's /users/@me/guilds endpoint is tightly rate-limited (HTTP 429), and we
    /// re-verify guild access directly with Discord on every dashboard view/write (see
    /// `verify_guild_access` in routes.rs) -- this cache avoids hammering that endpoint, and
    /// lets a rate-limited re-check fall back to the last known-good result instead of denying
    /// access outright.
    pub guild_cache: Arc<RwLock<HashMap<String, (Vec<auth::ManagedGuild>, chrono::DateTime<Utc>)>>>,
    pub config: Arc<AppConfig>,
    pub webauthn: Arc<Webauthn>,
    /// Passkey registration ceremony state, keyed by session token (registering a passkey
    /// requires being already logged in, so the session token identifies who it's for).
    pub webauthn_reg_state:
        Arc<RwLock<HashMap<String, (PasskeyRegistration, chrono::DateTime<Utc>)>>>,
    /// Login ceremony state (discoverable/usernameless, or scoped to a remembered user), keyed
    /// by a one-time ceremony id -- this flow runs BEFORE any session exists, so there is no
    /// session token to key it by.
    pub webauthn_auth_state:
        Arc<RwLock<HashMap<String, (AuthCeremonyState, chrono::DateTime<Utc>)>>>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL wajib diisi di .env");
    let pool = db::connect_and_migrate(&database_url).await?;

    let config = Arc::new(AppConfig {
        discord_client_id: std::env::var("DISCORD_CLIENT_ID")
            .expect("DISCORD_CLIENT_ID wajib diisi"),
        discord_client_secret: std::env::var("DISCORD_CLIENT_SECRET")
            .expect("DISCORD_CLIENT_SECRET wajib diisi"),
        discord_bot_token: std::env::var("DISCORD_BOT_TOKEN")
            .expect("DISCORD_BOT_TOKEN wajib diisi"),
        web_base_url: std::env::var("WEB_BASE_URL")
            .unwrap_or_else(|_| "http://localhost:8080".to_string()),
        cookie_secure: std::env::var("COOKIE_SECURE")
            .map(|v| v.trim().eq_ignore_ascii_case("true"))
            .unwrap_or(true),
        owner_discord_id: std::env::var("OWNER_DISCORD_ID")
            .expect("OWNER_DISCORD_ID wajib diisi")
            .parse()
            .expect("OWNER_DISCORD_ID harus berupa angka"),
    });

    let rp_origin = Url::parse(&config.web_base_url).expect("WEB_BASE_URL harus berupa URL valid");
    let rp_id = std::env::var("WEBAUTHN_RP_ID")
        .unwrap_or_else(|_| rp_origin.host_str().unwrap_or("localhost").to_string());
    let webauthn = Arc::new(
        WebauthnBuilder::new(&rp_id, &rp_origin)
            .expect("konfigurasi WebAuthn tidak valid")
            .rp_name("discord-event-bot")
            .build()
            .expect("gagal membangun instance WebAuthn"),
    );

    let sessions: Arc<RwLock<HashMap<String, Session>>> = Arc::new(RwLock::new(HashMap::new()));
    let guild_cache: Arc<
        RwLock<HashMap<String, (Vec<auth::ManagedGuild>, chrono::DateTime<Utc>)>>,
    > = Arc::new(RwLock::new(HashMap::new()));
    let webauthn_reg_state: Arc<
        RwLock<HashMap<String, (PasskeyRegistration, chrono::DateTime<Utc>)>>,
    > = Arc::new(RwLock::new(HashMap::new()));
    let webauthn_auth_state: Arc<
        RwLock<HashMap<String, (AuthCeremonyState, chrono::DateTime<Utc>)>>,
    > = Arc::new(RwLock::new(HashMap::new()));

    // Periodically drop expired sessions (and their guild_cache entry) so memory doesn't keep
    // growing over long uptime (self-hosted bot/web processes are usually never restarted).
    // Ceremony state is dropped after 5 minutes regardless of completion -- a WebAuthn ceremony
    // takes seconds, so anything older than that is abandoned.
    {
        let sessions = sessions.clone();
        let guild_cache = guild_cache.clone();
        let webauthn_reg_state = webauthn_reg_state.clone();
        let webauthn_auth_state = webauthn_auth_state.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(600));
            loop {
                interval.tick().await;
                let now = Utc::now();
                sessions.write().await.retain(|_, s| s.expires_at > now);
                let active_tokens: std::collections::HashSet<String> =
                    sessions.read().await.keys().cloned().collect();
                guild_cache
                    .write()
                    .await
                    .retain(|token, _| active_tokens.contains(token));
                webauthn_reg_state
                    .write()
                    .await
                    .retain(|_, (_, started_at)| (now - *started_at).num_minutes() < 5);
                webauthn_auth_state
                    .write()
                    .await
                    .retain(|_, (_, started_at)| (now - *started_at).num_minutes() < 5);
            }
        });
    }

    let state = AppState {
        pool,
        http: reqwest::Client::new(),
        sessions,
        guild_cache,
        config,
        webauthn,
        webauthn_reg_state,
        webauthn_auth_state,
    };

    let app: Router = routes::router(state);

    let addr = "0.0.0.0:8080";
    tracing::info!("web dashboard listening on {addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
