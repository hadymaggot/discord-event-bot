use axum::extract::{Form, Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use chrono::Utc;
use serde::Deserialize;

use crate::i18n::{self, t, Lang};
use crate::passkey;
use crate::{auth, discord_api, templates, AppState, Session};

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(home))
        .route("/login", get(login))
        .route("/callback", get(callback))
        .route("/logout", get(logout))
        .route("/lang/:code", get(set_lang))
        .route("/guild/:id", get(guild_dashboard))
        .route("/guild/:id/config", post(post_config))
        .route("/guild/:id/events", post(post_event))
        .route(
            "/guild/:id/events/:event_id/delete",
            post(post_delete_event),
        )
        .route("/passkey/setup", get(passkey::passkey_setup_page))
        .route("/passkey/:id/delete", post(passkey::delete_passkey))
        .route(
            "/webauthn/register/start",
            post(passkey::start_registration),
        )
        .route(
            "/webauthn/register/finish",
            post(passkey::finish_registration),
        )
        .route(
            "/webauthn/login/start",
            post(passkey::start_discoverable_login),
        )
        .route(
            "/webauthn/login/start-known",
            post(passkey::start_known_login),
        )
        .route("/webauthn/login/finish", post(passkey::finish_login))
        .route("/admin/approvals", get(passkey::admin_approvals_page))
        .route("/admin/approvals/:id/approve", post(passkey::approve_admin))
        .route("/admin/approvals/:id/revoke", post(passkey::revoke_admin))
        .with_state(state)
}

pub(crate) async fn get_session(
    state: &AppState,
    headers: &HeaderMap,
) -> Option<(String, Session)> {
    let token = auth::extract_session_token(headers)?;
    let sessions = state.sessions.read().await;
    let session = sessions.get(&token)?;
    if session.expires_at < Utc::now() {
        return None;
    }
    Some((token, session.clone()))
}

/// Whether this session's Discord account is an approved dashboard admin. Checked on every
/// protected request (not cached) so a revocation by the owner takes effect immediately,
/// instead of waiting for the session to expire.
pub(crate) async fn require_approved(state: &AppState, session: &Session) -> bool {
    db::queries::get_dashboard_admin(&state.pool, session.user_id as i64)
        .await
        .ok()
        .flatten()
        .map(|a| a.approved)
        .unwrap_or(false)
}

/// How long a successful "manageable guilds" lookup is trusted before re-checking Discord
/// again. Short enough that a revoked admin role still takes effect almost immediately, long
/// enough to avoid hammering Discord's tightly rate-limited /users/@me/guilds endpoint when
/// the user navigates between pages or submits a form right after loading a page.
const GUILD_CACHE_TTL_SECONDS: i64 = 20;

/// Fetches the user's live "manageable guilds" list, using a short-lived cache to avoid
/// repeated calls to Discord's /users/@me/guilds endpoint (it returns HTTP 429 quickly under
/// normal dashboard navigation). If Discord errors (most commonly 429), falls back to the
/// last known-good result for this session rather than failing the request outright.
async fn verified_guilds(
    state: &AppState,
    session_token: &str,
    access_token: &str,
) -> Vec<auth::ManagedGuild> {
    if let Some((guilds, fetched_at)) = state.guild_cache.read().await.get(session_token) {
        if (Utc::now() - *fetched_at).num_seconds() < GUILD_CACHE_TTL_SECONDS {
            return guilds.clone();
        }
    }

    match discord_api::fetch_manageable_guilds(
        &state.http,
        access_token,
        &state.config.discord_bot_token,
    )
    .await
    {
        Ok(guilds) => {
            state
                .guild_cache
                .write()
                .await
                .insert(session_token.to_string(), (guilds.clone(), Utc::now()));
            guilds
        }
        Err(err) => {
            tracing::warn!("failed to refresh manageable guilds (likely rate-limited by Discord), falling back to last known list: {err:?}");
            state
                .guild_cache
                .read()
                .await
                .get(session_token)
                .map(|(guilds, _)| guilds.clone())
                .unwrap_or_default()
        }
    }
}

/// Re-verifies guild access DIRECTLY with Discord using the user's access token (not just the
/// list captured at login) -- so a revoked admin role/permission on Discord takes effect for
/// every write action (create/delete event, change settings) within `GUILD_CACHE_TTL_SECONDS`,
/// instead of waiting for the session to end.
async fn verify_guild_access(
    state: &AppState,
    session_token: &str,
    session: &Session,
    guild_id: u64,
) -> bool {
    verified_guilds(state, session_token, &session.access_token)
        .await
        .iter()
        .any(|g| g.id == guild_id)
}

async fn set_lang(Path(code): Path<String>, headers: HeaderMap) -> Response {
    let lang = Lang::parse(&code).unwrap_or(Lang::En);
    let back = headers
        .get(header::REFERER)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("/")
        .to_string();
    let mut resp = Redirect::to(&back).into_response();
    resp.headers_mut()
        .insert(header::SET_COOKIE, i18n::lang_cookie_header(lang));
    resp
}

async fn home(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let lang = i18n::resolve_lang(&headers);
    let Some((_, session)) = get_session(&state, &headers).await else {
        return Html(templates::page_login(lang)).into_response();
    };

    // Re-checked on every load (not just at login) so the dashboard appears the moment the
    // owner approves, and disappears the moment they revoke -- no re-login dance needed.
    let admin = db::queries::get_dashboard_admin(&state.pool, session.user_id as i64)
        .await
        .ok()
        .flatten();

    let Some(admin) = admin else {
        return Html(templates::page_login(lang)).into_response();
    };

    if !admin.approved {
        return Html(templates::page_pending(lang, &session.username)).into_response();
    }

    let has_passkey =
        !db::queries::list_webauthn_credentials_for_user(&state.pool, session.user_id as i64)
            .await
            .unwrap_or_default()
            .is_empty();
    let pending_count = if admin.is_owner {
        db::queries::list_dashboard_admins(&state.pool)
            .await
            .unwrap_or_default()
            .iter()
            .filter(|a| !a.approved && !a.is_owner)
            .count()
    } else {
        0
    };

    Html(templates::page_home(
        lang,
        &session.username,
        &session.managed_guilds,
        has_passkey,
        admin.is_owner,
        pending_count,
    ))
    .into_response()
}

async fn login(State(state): State<AppState>) -> Redirect {
    let redirect_uri = format!("{}/callback", state.config.web_base_url);
    let url = format!(
        "https://discord.com/oauth2/authorize?client_id={}&redirect_uri={}&response_type=code&scope=identify%20guilds",
        state.config.discord_client_id,
        urlencoding::encode(&redirect_uri)
    );
    Redirect::to(&url)
}

#[derive(Deserialize)]
struct CallbackQuery {
    code: Option<String>,
}

async fn callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<CallbackQuery>,
) -> Response {
    let lang = i18n::resolve_lang(&headers);
    let Some(code) = q.code else {
        return (
            StatusCode::BAD_REQUEST,
            t(
                lang,
                "Login was cancelled or failed.",
                "Login dibatalkan atau gagal.",
            ),
        )
            .into_response();
    };
    let redirect_uri = format!("{}/callback", state.config.web_base_url);

    let result: anyhow::Result<(u64, String, String, String, Vec<auth::ManagedGuild>)> = async {
        let tokens = discord_api::exchange_code(
            &state.http,
            &state.config.discord_client_id,
            &state.config.discord_client_secret,
            &redirect_uri,
            &code,
        )
        .await?;
        let (user_id, username) =
            discord_api::fetch_current_user(&state.http, &tokens.access_token).await?;
        let managed_guilds = discord_api::fetch_manageable_guilds(
            &state.http,
            &tokens.access_token,
            &state.config.discord_bot_token,
        )
        .await?;
        Ok((
            user_id,
            username,
            tokens.access_token,
            tokens.refresh_token,
            managed_guilds,
        ))
    }
    .await;

    match result {
        Ok((user_id, username, access_token, refresh_token, managed_guilds)) => {
            let is_owner = user_id == state.config.owner_discord_id;
            let already_requested = db::queries::get_dashboard_admin(&state.pool, user_id as i64)
                .await
                .ok()
                .flatten()
                .is_some();

            if let Err(err) = db::queries::upsert_dashboard_admin_login(
                &state.pool,
                user_id as i64,
                &username,
                is_owner,
                &refresh_token,
            )
            .await
            {
                tracing::error!("failed to upsert dashboard admin: {err:?}");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    t(
                        lang,
                        "Failed to sign in with Discord.",
                        "Gagal login lewat Discord.",
                    ),
                )
                    .into_response();
            }

            // Notify the owner by DM on a genuinely NEW access request, not on every repeat
            // login by someone who is already pending -- avoids spamming the owner.
            if !is_owner && !already_requested {
                let http = state.http.clone();
                let bot_token = state.config.discord_bot_token.clone();
                let owner_id = state.config.owner_discord_id;
                let web_base_url = state.config.web_base_url.clone();
                let requester_username = username.clone();
                tokio::spawn(async move {
                    let content = format!(
                        "Permintaan akses dashboard baru dari **{requester_username}** (ID: {user_id}). Tinjau di {web_base_url}/admin/approvals"
                    );
                    if let Err(err) =
                        discord_api::send_dm(&http, &bot_token, owner_id, &content).await
                    {
                        tracing::warn!("failed to DM owner about new access request: {err:?}");
                    }
                });
            }

            // A session is created even while pending -- `home()` re-checks approval on every
            // load, so reloading "/" later (no second Discord login needed) is enough to see
            // the dashboard the moment the owner approves.
            let token = auth::generate_token();
            let session = Session {
                user_id,
                username,
                managed_guilds: managed_guilds.clone(),
                access_token,
                expires_at: Utc::now() + chrono::Duration::hours(24),
            };
            state.sessions.write().await.insert(token.clone(), session);
            state
                .guild_cache
                .write()
                .await
                .insert(token.clone(), (managed_guilds, Utc::now()));

            let mut resp = Redirect::to("/").into_response();
            resp.headers_mut().insert(
                header::SET_COOKIE,
                auth::session_cookie_header(&token, state.config.cookie_secure),
            );
            resp
        }
        Err(err) => {
            tracing::error!("OAuth callback failed: {err:?}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                t(
                    lang,
                    "Failed to sign in with Discord.",
                    "Gagal login lewat Discord.",
                ),
            )
                .into_response()
        }
    }
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(token) = auth::extract_session_token(&headers) {
        state.sessions.write().await.remove(&token);
        state.guild_cache.write().await.remove(&token);
    }
    let mut resp = Redirect::to("/").into_response();
    resp.headers_mut().insert(
        header::SET_COOKIE,
        auth::clear_cookie_header(state.config.cookie_secure),
    );
    resp
}

async fn guild_dashboard(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(guild_id): Path<u64>,
) -> Response {
    let lang = i18n::resolve_lang(&headers);
    let Some((session_token, session)) = get_session(&state, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    if !require_approved(&state, &session).await {
        return Redirect::to("/").into_response();
    }
    if !verify_guild_access(&state, &session_token, &session, guild_id).await {
        return (
            StatusCode::FORBIDDEN,
            t(
                lang,
                "You don't have access to this server.",
                "Kamu tidak punya akses ke server ini.",
            ),
        )
            .into_response();
    }
    let managed_guild = session.managed_guilds.iter().find(|g| g.id == guild_id);
    let guild_name = managed_guild
        .map(|g| g.name.clone())
        .unwrap_or_else(|| guild_id.to_string());
    let guild_icon = managed_guild.and_then(|g| g.icon.clone());

    let config = match db::queries::get_guild_config(&state.pool, guild_id as i64).await {
        Ok(c) => c,
        Err(err) => {
            tracing::error!("{err:?}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                t(
                    lang,
                    "Failed to load configuration.",
                    "Gagal memuat konfigurasi.",
                ),
            )
                .into_response();
        }
    };

    let channels =
        discord_api::fetch_text_channels(&state.http, &state.config.discord_bot_token, guild_id)
            .await
            .unwrap_or_default();
    let roles = discord_api::fetch_roles(&state.http, &state.config.discord_bot_token, guild_id)
        .await
        .unwrap_or_default();

    let events = match db::queries::list_events_for_guild(&state.pool, guild_id as i64).await {
        Ok(e) => e,
        Err(err) => {
            tracing::error!("{err:?}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                t(lang, "Failed to load events.", "Gagal memuat event."),
            )
                .into_response();
        }
    };

    let mut events_with_counts = Vec::new();
    for event in events {
        let counts = db::queries::rsvp_counts(&state.pool, event.id)
            .await
            .unwrap_or_default();
        events_with_counts.push((event, counts));
    }

    Html(templates::page_guild(
        lang,
        guild_id,
        &guild_name,
        guild_icon.as_deref(),
        config.as_ref(),
        &channels,
        &roles,
        &events_with_counts,
    ))
    .into_response()
}

#[derive(Deserialize)]
struct ConfigForm {
    announce_channel_id: String,
    mention_role_id: String,
    timezone: String,
    default_reminder_minutes: String,
    translate_languages: String,
}

async fn post_config(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(guild_id): Path<u64>,
    Form(form): Form<ConfigForm>,
) -> Response {
    let lang = i18n::resolve_lang(&headers);
    let Some((session_token, session)) = get_session(&state, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    if !require_approved(&state, &session).await {
        return Redirect::to("/").into_response();
    }
    if !verify_guild_access(&state, &session_token, &session, guild_id).await {
        return (
            StatusCode::FORBIDDEN,
            t(
                lang,
                "You don't have access to this server.",
                "Kamu tidak punya akses ke server ini.",
            ),
        )
            .into_response();
    }

    let Ok(announce_channel_id) = form.announce_channel_id.parse::<i64>() else {
        return (
            StatusCode::BAD_REQUEST,
            t(
                lang,
                "You must choose an announcement channel.",
                "Channel pengumuman wajib dipilih.",
            ),
        )
            .into_response();
    };
    let mention_role_id = if form.mention_role_id.trim().is_empty() {
        None
    } else {
        form.mention_role_id.parse::<i64>().ok()
    };
    if !db::time::is_valid_timezone(&form.timezone) {
        return (
            StatusCode::BAD_REQUEST,
            t(lang, "Invalid timezone.", "Timezone tidak valid."),
        )
            .into_response();
    }
    let Some(reminders) = db::time::parse_reminder_minutes(&form.default_reminder_minutes) else {
        return (
            StatusCode::BAD_REQUEST,
            t(
                lang,
                "Invalid reminder format.",
                "Format reminder tidak valid.",
            ),
        )
            .into_response();
    };
    let translate_languages: Vec<String> = form
        .translate_languages
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    if let Err(err) = db::queries::upsert_guild_config(
        &state.pool,
        guild_id as i64,
        Some(announce_channel_id),
        mention_role_id,
        &form.timezone,
        &reminders,
        &translate_languages,
    )
    .await
    {
        tracing::error!("{err:?}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            t(
                lang,
                "Failed to save settings.",
                "Gagal menyimpan pengaturan.",
            ),
        )
            .into_response();
    }

    Redirect::to(&format!("/guild/{guild_id}")).into_response()
}

#[derive(Deserialize)]
struct EventForm {
    title: String,
    description: String,
    start_time: String,
    /// JSON-encoded array of recurrence rules, e.g. `[{"frequency":"weekly","weekday":1,"time_minutes":600}]`.
    /// Empty string/array means "does not repeat".
    recurrence_rules: String,
    max_participants: String,
}

#[derive(Deserialize)]
struct RecurrenceRuleInput {
    frequency: String,
    weekday: Option<i16>,
    time_minutes: i16,
}

/// Parses and validates the `recurrence_rules` JSON field. Returns `None` on malformed input
/// (caller turns that into a 400), or `Some(vec![])` for "does not repeat".
fn parse_recurrence_rules(raw: &str) -> Option<Vec<(String, Option<i16>, i16)>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    let inputs: Vec<RecurrenceRuleInput> = serde_json::from_str(trimmed).ok()?;
    let mut rules = Vec::with_capacity(inputs.len());
    for input in inputs {
        if !matches!(input.frequency.as_str(), "daily" | "weekly" | "monthly") {
            return None;
        }
        if !(0..1440).contains(&input.time_minutes) {
            return None;
        }
        let weekday = if input.frequency == "weekly" {
            match input.weekday {
                Some(w) if (0..=6).contains(&w) => Some(w),
                _ => return None,
            }
        } else {
            None
        };
        rules.push((input.frequency, weekday, input.time_minutes));
    }
    Some(rules)
}

async fn post_event(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(guild_id): Path<u64>,
    Form(form): Form<EventForm>,
) -> Response {
    let lang = i18n::resolve_lang(&headers);
    let Some((session_token, session)) = get_session(&state, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    if !require_approved(&state, &session).await {
        return Redirect::to("/").into_response();
    }
    if !verify_guild_access(&state, &session_token, &session, guild_id).await {
        return (
            StatusCode::FORBIDDEN,
            t(
                lang,
                "You don't have access to this server.",
                "Kamu tidak punya akses ke server ini.",
            ),
        )
            .into_response();
    }

    if form.title.trim().is_empty() || form.title.len() > 256 {
        return (
            StatusCode::BAD_REQUEST,
            t(
                lang,
                "Title must be 1-256 characters.",
                "Judul wajib 1-256 karakter.",
            ),
        )
            .into_response();
    }
    if form.description.len() > 2000 {
        return (
            StatusCode::BAD_REQUEST,
            t(
                lang,
                "Description is too long (max 2000 characters).",
                "Deskripsi terlalu panjang (maks 2000 karakter).",
            ),
        )
            .into_response();
    }

    let config = db::queries::get_guild_config(&state.pool, guild_id as i64)
        .await
        .ok()
        .flatten();
    let Some(config) = config else {
        return (
            StatusCode::BAD_REQUEST,
            t(
                lang,
                "Set up the server (announcement channel) before creating an event.",
                "Atur konfigurasi server dulu (channel pengumuman) sebelum membuat event.",
            ),
        )
            .into_response();
    };
    let Some(announce_channel_id) = config.announce_channel_id else {
        return (
            StatusCode::BAD_REQUEST,
            t(
                lang,
                "Announcement channel is not set yet.",
                "Channel pengumuman belum diatur.",
            ),
        )
            .into_response();
    };

    let Some(start_time_utc) = db::time::local_to_utc(&config.timezone, &form.start_time) else {
        return (
            StatusCode::BAD_REQUEST,
            t(
                lang,
                "Invalid time format. Use YYYY-MM-DD HH:MM.",
                "Format waktu salah. Gunakan YYYY-MM-DD HH:MM.",
            ),
        )
            .into_response();
    };
    let Some(recurrence_rules) = parse_recurrence_rules(&form.recurrence_rules) else {
        return (
            StatusCode::BAD_REQUEST,
            t(
                lang,
                "Invalid recurrence rules.",
                "Aturan recurrence tidak valid.",
            ),
        )
            .into_response();
    };
    let max_participants = form.max_participants.trim().parse::<i32>().ok();

    let event = match db::queries::create_event(
        &state.pool,
        guild_id as i64,
        announce_channel_id,
        session.user_id as i64,
        &form.title,
        &form.description,
        start_time_utc,
        "none",
        max_participants,
        &config.default_reminder_minutes,
    )
    .await
    {
        Ok(e) => e,
        Err(err) => {
            tracing::error!("{err:?}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                t(lang, "Failed to create event.", "Gagal membuat event."),
            )
                .into_response();
        }
    };

    if !recurrence_rules.is_empty() {
        if let Err(err) =
            db::queries::replace_recurrence_rules(&state.pool, event.id, &recurrence_rules).await
        {
            tracing::error!("failed to save recurrence rules: {err:?}");
        }
    }

    match discord_api::post_event_announcement(
        &state.http,
        &state.config.discord_bot_token,
        announce_channel_id,
        &event,
    )
    .await
    {
        Ok(message_id) => {
            if let Err(err) =
                db::queries::set_announcement_message_id(&state.pool, event.id, message_id).await
            {
                tracing::error!("failed to save announcement message id: {err:?}");
            }
        }
        Err(err) => tracing::error!("failed to send event announcement to Discord: {err:?}"),
    }

    Redirect::to(&format!("/guild/{guild_id}")).into_response()
}

async fn post_delete_event(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((guild_id, event_id)): Path<(u64, uuid::Uuid)>,
) -> Response {
    let lang = i18n::resolve_lang(&headers);
    let Some((session_token, session)) = get_session(&state, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    if !require_approved(&state, &session).await {
        return Redirect::to("/").into_response();
    }
    if !verify_guild_access(&state, &session_token, &session, guild_id).await {
        return (
            StatusCode::FORBIDDEN,
            t(
                lang,
                "You don't have access to this server.",
                "Kamu tidak punya akses ke server ini.",
            ),
        )
            .into_response();
    }

    if let Err(err) = db::queries::cancel_event(&state.pool, guild_id as i64, event_id).await {
        tracing::error!("{err:?}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            t(lang, "Failed to cancel event.", "Gagal membatalkan event."),
        )
            .into_response();
    }

    Redirect::to(&format!("/guild/{guild_id}")).into_response()
}
