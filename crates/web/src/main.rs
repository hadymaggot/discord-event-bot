mod auth;
mod discord_api;
mod i18n;
mod routes;
mod templates;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use chrono::Utc;
use tokio::sync::RwLock;

pub use auth::Session;

pub struct AppConfig {
    pub discord_client_id: String,
    pub discord_client_secret: String,
    pub discord_bot_token: String,
    pub web_base_url: String,
    /// Must be true in production (HTTPS via Cloudflare Tunnel) so the session cookie is
    /// never sent over plain HTTP. Set `COOKIE_SECURE=false` only for local dev without TLS.
    pub cookie_secure: bool,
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
    });

    let sessions: Arc<RwLock<HashMap<String, Session>>> = Arc::new(RwLock::new(HashMap::new()));
    let guild_cache: Arc<
        RwLock<HashMap<String, (Vec<auth::ManagedGuild>, chrono::DateTime<Utc>)>>,
    > = Arc::new(RwLock::new(HashMap::new()));

    // Periodically drop expired sessions (and their guild_cache entry) so memory doesn't keep
    // growing over long uptime (self-hosted bot/web processes are usually never restarted).
    {
        let sessions = sessions.clone();
        let guild_cache = guild_cache.clone();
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
            }
        });
    }

    let state = AppState {
        pool,
        http: reqwest::Client::new(),
        sessions,
        guild_cache,
        config,
    };

    let app: Router = routes::router(state);

    let addr = "0.0.0.0:8080";
    tracing::info!("web dashboard listening on {addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
