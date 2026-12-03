use axum::extract::{Json, Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use webauthn_rs::prelude::{
    DiscoverableAuthentication, DiscoverableKey, Passkey, PasskeyAuthentication,
    PublicKeyCredential, RegisterPublicKeyCredential, RequestChallengeResponse,
};

use crate::i18n::{self, t};
use crate::routes::{get_session, require_approved};
use crate::{auth, discord_api, templates, AppState, Session};

/// Login ceremony state: either a fully discoverable/usernameless lookup (no hint about who is
/// logging in), or one scoped to a specific user's credentials. The scoped variant exists
/// because some WebAuthn authenticators/extensions (observed with the Bitwarden browser
/// extension) fail to resolve a resident credential when asked with an empty
/// `allowCredentials` list, even though the credential is registered correctly -- passing an
/// explicit, non-empty `allowCredentials` (this variant) works reliably across authenticators.
/// The client remembers the last signed-in Discord user id (`localStorage`) and prefers this
/// path whenever that hint is available, falling back to the discoverable path otherwise.
pub enum AuthCeremonyState {
    Discoverable(DiscoverableAuthentication),
    Known {
        discord_user_id: i64,
        state: PasskeyAuthentication,
    },
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

async fn is_owner(state: &AppState, session: &Session) -> bool {
    matches!(
        db::queries::get_dashboard_admin(&state.pool, session.user_id as i64).await,
        Ok(Some(a)) if a.is_owner
    )
}

// ---------- passkey setup (session required) ----------

pub async fn passkey_setup_page(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let lang = i18n::resolve_lang(&headers);
    let Some((_, session)) = get_session(&state, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    if !require_approved(&state, &session).await {
        return Redirect::to("/").into_response();
    }
    let creds =
        db::queries::list_webauthn_credentials_for_user(&state.pool, session.user_id as i64)
            .await
            .unwrap_or_default();
    Html(templates::page_passkey_setup(lang, session.user_id, &creds)).into_response()
}

pub async fn start_registration(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some((session_token, session)) = get_session(&state, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !require_approved(&state, &session).await {
        return StatusCode::FORBIDDEN.into_response();
    }

    let existing =
        db::queries::list_webauthn_credentials_for_user(&state.pool, session.user_id as i64)
            .await
            .unwrap_or_default();
    let exclude: Vec<_> = existing
        .iter()
        .filter_map(|c| serde_json::from_value::<Passkey>(c.passkey_data.clone()).ok())
        .map(|pk| pk.cred_id().clone())
        .collect();

    let user_uuid = auth::uuid_from_discord_id(session.user_id);
    match state.webauthn.start_passkey_registration(
        user_uuid,
        &session.username,
        &session.username,
        Some(exclude),
    ) {
        Ok((ccr, reg_state)) => {
            state
                .webauthn_reg_state
                .write()
                .await
                .insert(session_token, (reg_state, Utc::now()));
            Json(ccr).into_response()
        }
        Err(err) => {
            tracing::error!("failed to start passkey registration: {err:?}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

pub async fn finish_registration(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(cred): Json<RegisterPublicKeyCredential>,
) -> Response {
    let Some((session_token, session)) = get_session(&state, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !require_approved(&state, &session).await {
        return StatusCode::FORBIDDEN.into_response();
    }

    let Some((reg_state, _)) = state
        .webauthn_reg_state
        .write()
        .await
        .remove(&session_token)
    else {
        return (StatusCode::BAD_REQUEST, "ceremony kadaluarsa, coba lagi").into_response();
    };

    let passkey = match state
        .webauthn
        .finish_passkey_registration(&cred, &reg_state)
    {
        Ok(pk) => pk,
        Err(err) => {
            tracing::error!("failed to finish passkey registration: {err:?}");
            return (StatusCode::BAD_REQUEST, "gagal mendaftarkan passkey").into_response();
        }
    };

    let passkey_json = match serde_json::to_value(&passkey) {
        Ok(v) => v,
        Err(err) => {
            tracing::error!("{err:?}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    if let Err(err) = db::queries::insert_webauthn_credential(
        &state.pool,
        passkey.cred_id().as_ref(),
        session.user_id as i64,
        &passkey_json,
        "Passkey",
    )
    .await
    {
        tracing::error!("{err:?}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    StatusCode::OK.into_response()
}

pub async fn delete_passkey(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(credential_id_hex): Path<String>,
) -> Response {
    let Some((_, session)) = get_session(&state, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    let Some(credential_id) = hex_decode(&credential_id_hex) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let _ = db::queries::delete_webauthn_credential(
        &state.pool,
        session.user_id as i64,
        &credential_id,
    )
    .await;
    Redirect::to("/passkey/setup").into_response()
}

// ---------- discoverable (usernameless) login -- no session required ----------

#[derive(Serialize)]
struct StartLoginResponse {
    ceremony_id: String,
    #[serde(flatten)]
    challenge: RequestChallengeResponse,
}

pub async fn start_discoverable_login(State(state): State<AppState>) -> Response {
    match state.webauthn.start_discoverable_authentication() {
        Ok((rcr, auth_state)) => {
            let ceremony_id = auth::generate_token();
            state.webauthn_auth_state.write().await.insert(
                ceremony_id.clone(),
                (AuthCeremonyState::Discoverable(auth_state), Utc::now()),
            );
            Json(StartLoginResponse {
                ceremony_id,
                challenge: rcr,
            })
            .into_response()
        }
        Err(err) => {
            tracing::error!("failed to start discoverable authentication: {err:?}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[derive(Deserialize)]
pub struct StartKnownLoginRequest {
    discord_user_id: String,
}

/// Starts a login scoped to a remembered Discord user id (see `AuthCeremonyState` doc comment
/// for why this path exists alongside the discoverable one). Returns 404 if that user has no
/// registered passkeys, so the client can fall back to the discoverable flow.
pub async fn start_known_login(
    State(state): State<AppState>,
    Json(body): Json<StartKnownLoginRequest>,
) -> Response {
    let Ok(discord_user_id) = body.discord_user_id.trim().parse::<i64>() else {
        return StatusCode::BAD_REQUEST.into_response();
    };

    let creds = db::queries::list_webauthn_credentials_for_user(&state.pool, discord_user_id)
        .await
        .unwrap_or_default();
    let passkeys: Vec<Passkey> = creds
        .iter()
        .filter_map(|c| serde_json::from_value::<Passkey>(c.passkey_data.clone()).ok())
        .collect();
    if passkeys.is_empty() {
        return StatusCode::NOT_FOUND.into_response();
    }

    match state.webauthn.start_passkey_authentication(&passkeys) {
        Ok((rcr, auth_state)) => {
            let ceremony_id = auth::generate_token();
            state.webauthn_auth_state.write().await.insert(
                ceremony_id.clone(),
                (
                    AuthCeremonyState::Known {
                        discord_user_id,
                        state: auth_state,
                    },
                    Utc::now(),
                ),
            );
            Json(StartLoginResponse {
                ceremony_id,
                challenge: rcr,
            })
            .into_response()
        }
        Err(err) => {
            tracing::error!("failed to start known-user passkey authentication: {err:?}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[derive(Deserialize)]
pub struct FinishLoginRequest {
    ceremony_id: String,
    credential: PublicKeyCredential,
}

#[derive(Serialize)]
struct LoginErrorBody {
    error: String,
}

fn login_error(status: StatusCode, message: &str) -> Response {
    (
        status,
        Json(LoginErrorBody {
            error: message.to_string(),
        }),
    )
        .into_response()
}

pub async fn finish_login(
    State(state): State<AppState>,
    Json(body): Json<FinishLoginRequest>,
) -> Response {
    let Some((ceremony_state, _)) = state
        .webauthn_auth_state
        .write()
        .await
        .remove(&body.ceremony_id)
    else {
        return login_error(StatusCode::BAD_REQUEST, "ceremony kadaluarsa, coba lagi");
    };

    // Both branches resolve to (discord_user_id, the finish-authentication result) -- each
    // needs its own finishing call (discoverable needs `creds` fetched first to build the
    // candidate key list; the known-user path already carries its own ceremony state), so
    // everything is resolved together here rather than in two separate matches over
    // `ceremony_state` by value.
    let (discord_user_id, auth_result) = match ceremony_state {
        AuthCeremonyState::Discoverable(auth_state) => {
            let (user_uuid, _cred_id) = match state
                .webauthn
                .identify_discoverable_authentication(&body.credential)
            {
                Ok(v) => v,
                Err(err) => {
                    tracing::warn!("failed to identify discoverable credential: {err:?}");
                    return login_error(StatusCode::UNAUTHORIZED, "passkey tidak dikenali");
                }
            };
            let discord_user_id = auth::discord_id_from_uuid(user_uuid) as i64;
            let creds =
                db::queries::list_webauthn_credentials_for_user(&state.pool, discord_user_id)
                    .await
                    .unwrap_or_default();
            let discoverable_keys: Vec<DiscoverableKey> = creds
                .iter()
                .filter_map(|c| serde_json::from_value::<Passkey>(c.passkey_data.clone()).ok())
                .map(|pk| DiscoverableKey::from(&pk))
                .collect();
            let result = state.webauthn.finish_discoverable_authentication(
                &body.credential,
                auth_state,
                &discoverable_keys,
            );
            (discord_user_id, result)
        }
        AuthCeremonyState::Known {
            discord_user_id,
            state: ast,
        } => {
            let result = state
                .webauthn
                .finish_passkey_authentication(&body.credential, &ast);
            (discord_user_id, result)
        }
    };
    let auth_result = match auth_result {
        Ok(r) => r,
        Err(err) => {
            tracing::warn!("failed to finish passkey authentication: {err:?}");
            return login_error(StatusCode::UNAUTHORIZED, "verifikasi passkey gagal");
        }
    };

    let admin = match db::queries::get_dashboard_admin(&state.pool, discord_user_id).await {
        Ok(Some(a)) if a.approved => a,
        _ => return login_error(StatusCode::FORBIDDEN, "akun belum disetujui"),
    };

    let creds = db::queries::list_webauthn_credentials_for_user(&state.pool, discord_user_id)
        .await
        .unwrap_or_default();

    // Persist the updated signature counter back onto the matching stored credential.
    for c in &creds {
        if let Ok(mut pk) = serde_json::from_value::<Passkey>(c.passkey_data.clone()) {
            if pk.cred_id().as_ref() == auth_result.cred_id().as_ref() {
                pk.update_credential(&auth_result);
                if let Ok(updated_json) = serde_json::to_value(&pk) {
                    let _ = db::queries::update_webauthn_credential_counter(
                        &state.pool,
                        &c.credential_id,
                        &updated_json,
                    )
                    .await;
                }
                break;
            }
        }
    }

    let Some(refresh_token) = admin.discord_refresh_token.clone() else {
        return login_error(
            StatusCode::CONFLICT,
            "sesi Discord kedaluwarsa, silakan masuk ulang lewat Discord",
        );
    };

    let tokens = match discord_api::refresh_access_token(
        &state.http,
        &state.config.discord_client_id,
        &state.config.discord_client_secret,
        &refresh_token,
    )
    .await
    {
        Ok(t) => t,
        Err(err) => {
            tracing::error!("failed to refresh discord access token: {err:?}");
            return login_error(
                StatusCode::CONFLICT,
                "sesi Discord kedaluwarsa, silakan masuk ulang lewat Discord",
            );
        }
    };
    let _ =
        db::queries::set_discord_refresh_token(&state.pool, discord_user_id, &tokens.refresh_token)
            .await;

    let managed_guilds = discord_api::fetch_manageable_guilds(
        &state.http,
        &tokens.access_token,
        &state.config.discord_bot_token,
    )
    .await
    .unwrap_or_default();

    let token = auth::generate_token();
    let session = Session {
        user_id: discord_user_id as u64,
        username: admin.username.clone(),
        managed_guilds: managed_guilds.clone(),
        access_token: tokens.access_token,
        expires_at: Utc::now() + chrono::Duration::hours(24),
    };
    state.sessions.write().await.insert(token.clone(), session);
    state
        .guild_cache
        .write()
        .await
        .insert(token.clone(), (managed_guilds, Utc::now()));

    // `discord_user_id` is returned as a string (not a JSON number) because Discord snowflake
    // ids can exceed JavaScript's safe integer range -- the client only round-trips it back as
    // an opaque hint for the next login's `/webauthn/login/start-known` call.
    let mut resp = Json(serde_json::json!({
        "ok": true,
        "discord_user_id": discord_user_id.to_string(),
    }))
    .into_response();
    resp.headers_mut().insert(
        header::SET_COOKIE,
        auth::session_cookie_header(&token, state.config.cookie_secure),
    );
    resp
}

// ---------- admin approvals (owner only) ----------

pub async fn admin_approvals_page(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let lang = i18n::resolve_lang(&headers);
    let Some((_, session)) = get_session(&state, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    if !is_owner(&state, &session).await {
        return (
            StatusCode::FORBIDDEN,
            t(lang, "Owner only.", "Khusus pemilik."),
        )
            .into_response();
    }
    let admins = db::queries::list_dashboard_admins(&state.pool)
        .await
        .unwrap_or_default();
    Html(templates::page_admin_approvals(lang, &admins)).into_response()
}

pub async fn approve_admin(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(discord_user_id): Path<i64>,
) -> Response {
    let Some((_, session)) = get_session(&state, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    if !is_owner(&state, &session).await {
        return StatusCode::FORBIDDEN.into_response();
    }
    let _ = db::queries::approve_dashboard_admin(&state.pool, discord_user_id).await;
    tracing::info!(
        "admin {discord_user_id} approved by owner {}",
        session.user_id
    );

    let http = state.http.clone();
    let bot_token = state.config.discord_bot_token.clone();
    let web_base_url = state.config.web_base_url.clone();
    tokio::spawn(async move {
        let content = format!(
            "Akses dashboard kamu sudah disetujui. Masuk di {web_base_url} dan siapkan passkey supaya tidak perlu login lewat Discord lagi."
        );
        if let Err(err) =
            discord_api::send_dm(&http, &bot_token, discord_user_id as u64, &content).await
        {
            tracing::warn!("failed to DM approved admin: {err:?}");
        }
    });

    Redirect::to("/admin/approvals").into_response()
}

pub async fn revoke_admin(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(discord_user_id): Path<i64>,
) -> Response {
    let Some((_, session)) = get_session(&state, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    if !is_owner(&state, &session).await {
        return StatusCode::FORBIDDEN.into_response();
    }
    let _ = db::queries::revoke_dashboard_admin(&state.pool, discord_user_id).await;
    tracing::info!(
        "admin {discord_user_id} revoked by owner {}",
        session.user_id
    );

    // Kick out any currently active session for the revoked admin right away, instead of
    // leaving it valid until it naturally expires.
    let revoked_user_id = discord_user_id as u64;
    let stale_tokens: Vec<String> = state
        .sessions
        .read()
        .await
        .iter()
        .filter(|(_, s)| s.user_id == revoked_user_id)
        .map(|(token, _)| token.clone())
        .collect();
    if !stale_tokens.is_empty() {
        let mut sessions = state.sessions.write().await;
        let mut guild_cache = state.guild_cache.write().await;
        for token in &stale_tokens {
            sessions.remove(token);
            guild_cache.remove(token);
        }
    }

    Redirect::to("/admin/approvals").into_response()
}
