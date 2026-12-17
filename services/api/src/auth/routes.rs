//! `/v1/auth/*` and `/v1/me*`.
//!
//! Clients identify themselves with `X-Client: web | mobile` (default `mobile`):
//! * mobile — the refresh token travels in JSON bodies (stored in the device keystore);
//! * web    — the refresh token lives only in the `tt_refresh` cookie (HttpOnly, Secure,
//!   SameSite=Strict, Path=/v1/auth). Cookie-based refresh requires the custom header,
//!   which forces a CORS preflight and so blocks cross-site form posts.

use std::net::SocketAddr;

use axum::{
    Json, Router,
    extract::{ConnectInfo, FromRequestParts, State},
    http::{HeaderMap, StatusCode, request::Parts},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use serde::{Deserialize, Serialize};
use tokio::sync::OnceCell;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    extract::AuthUser,
    jwt::{ACCESS_TTL, Role},
    password, rate_limit,
    refresh::{self, Client},
};
use crate::{
    db,
    error::{ApiError, FieldError},
    state::AppState,
};

pub const REFRESH_COOKIE: &str = "tt_refresh";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/refresh", post(refresh_session))
        .route("/auth/logout", post(logout))
        .route("/me", get(me))
        .route("/me/password", put(change_password))
}

// ---------- DTOs ----------

#[derive(Deserialize, ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
    /// Organization to sign in to; defaults to the oldest active membership.
    pub organization_id: Option<Uuid>,
}

#[derive(Deserialize, ToSchema, Default)]
pub struct RefreshRequest {
    /// Required for mobile clients; web clients use the `tt_refresh` cookie.
    pub refresh_token: Option<String>,
}

#[derive(Serialize, ToSchema, Clone)]
pub struct OrgRef {
    pub id: Uuid,
    pub name: String,
}

#[derive(Serialize, ToSchema)]
pub struct MeResponse {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub role: Role,
    pub organization: Option<OrgRef>,
}

#[derive(Serialize, ToSchema)]
pub struct TokenResponse {
    pub access_token: String,
    pub token_type: &'static str,
    /// Access-token lifetime in seconds.
    pub expires_in: u64,
    /// Present for mobile clients only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    pub user: MeResponse,
}

#[derive(Deserialize, ToSchema)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

// ---------- request helpers ----------

/// Client IP: the TCP peer, or the first `X-Forwarded-For` hop when `TRUST_PROXY=true`.
pub struct ClientIp(pub String);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        if state.config.trust_proxy
            && let Some(ip) = parts
                .headers
                .get("x-forwarded-for")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(',').next())
                .map(str::trim)
                .filter(|v| !v.is_empty())
        {
            return Ok(Self(ip.to_owned()));
        }
        let ip = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ConnectInfo(addr)| addr.ip().to_string())
            .unwrap_or_else(|| "unknown".into());
        Ok(Self(ip))
    }
}

fn client_of(headers: &HeaderMap) -> Client {
    match headers.get("x-client").and_then(|v| v.to_str().ok()) {
        Some(v) if v.eq_ignore_ascii_case("web") => Client::Web,
        _ => Client::Mobile,
    }
}

pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

#[derive(sqlx::FromRow)]
struct UserRow {
    id: Uuid,
    name: String,
    email: String,
    is_platform_admin: bool,
}

#[derive(sqlx::FromRow)]
struct LoginRow {
    id: Uuid,
    name: String,
    email: String,
    password_hash: String,
    is_platform_admin: bool,
}

#[derive(sqlx::FromRow)]
struct MembershipRow {
    organization_id: Uuid,
    organization_name: String,
    role: String,
    disabled_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Picks the role and organization for a session; `None` when the user may not sign in there.
async fn resolve_access(
    state: &AppState,
    user_id: Uuid,
    is_platform_admin: bool,
    requested_org: Option<Uuid>,
) -> Result<Option<(Role, Option<OrgRef>)>, ApiError> {
    let memberships: Vec<MembershipRow> = sqlx::query_as(
        "SELECT organization_id, organization_name, role::text AS role, disabled_at FROM auth_memberships($1)",
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await?;
    let active = memberships.into_iter().filter(|m| m.disabled_at.is_none());
    let pick = match requested_org {
        Some(org) => active.into_iter().find(|m| m.organization_id == org),
        None if is_platform_admin => return Ok(Some((Role::PlatformAdmin, None))),
        None => active.into_iter().next(),
    };
    Ok(pick.map(|m| {
        let role = if m.role == "org_admin" {
            Role::OrgAdmin
        } else {
            Role::Talent
        };
        (
            role,
            Some(OrgRef {
                id: m.organization_id,
                name: m.organization_name,
            }),
        )
    }))
}

fn refresh_cookie(state: &AppState, token: String) -> Cookie<'static> {
    Cookie::build((REFRESH_COOKIE, token))
        .http_only(true)
        .secure(state.config.cookie_secure)
        .same_site(SameSite::Strict)
        .path("/v1/auth")
        .max_age(cookie::time::Duration::days(refresh::REFRESH_TTL_DAYS))
        .build()
}

fn clear_cookie(state: &AppState) -> Cookie<'static> {
    let mut cookie = refresh_cookie(state, String::new());
    cookie.make_removal();
    cookie
}

fn token_response(
    state: &AppState,
    jar: CookieJar,
    client: Client,
    user: MeResponse,
    refresh_token: String,
) -> Result<Response, ApiError> {
    let access_token = state
        .jwt
        .issue(user.id, user.organization.as_ref().map(|o| o.id), user.role)?;
    let (jar, body_token) = match client {
        Client::Web => (jar.add(refresh_cookie(state, refresh_token)), None),
        Client::Mobile => (jar, Some(refresh_token)),
    };
    let body = TokenResponse {
        access_token,
        token_type: "Bearer",
        expires_in: ACCESS_TTL.as_secs(),
        refresh_token: body_token,
        user,
    };
    Ok((jar, Json(body)).into_response())
}

/// A real Argon2 hash used to spend the same time when the email does not exist.
async fn dummy_hash() -> &'static str {
    static HASH: OnceCell<String> = OnceCell::const_new();
    HASH.get_or_init(|| async {
        password::hash("timing-equalizer".into())
            .await
            .unwrap_or_default()
    })
    .await
}

// ---------- handlers ----------

/// Sign in with email and password.
#[utoipa::path(
    post, path = "/v1/auth/login", tag = "auth",
    request_body = LoginRequest,
    params(("x-client" = Option<String>, Header, description = "`web` or `mobile` (default)")),
    responses(
        (status = 200, body = TokenResponse),
        (status = 401, body = crate::error::Problem),
        (status = 429, body = crate::error::Problem, description = "Too many failed attempts; see Retry-After"),
    )
)]
pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    jar: CookieJar,
    Json(req): Json<LoginRequest>,
) -> Result<Response, ApiError> {
    let email = normalize_email(&req.email);
    if email.is_empty() || req.password.is_empty() {
        return Err(ApiError::Unauthorized);
    }
    rate_limit::check(&state, &ip, &email).await?;

    let row: Option<LoginRow> =
        sqlx::query_as("SELECT id, name, email, password_hash, is_platform_admin FROM auth_find_user($1)")
            .bind(&email)
            .fetch_optional(&state.db)
            .await?;

    let verified = match &row {
        Some(u) => password::verify(req.password.clone(), u.password_hash.clone()).await?,
        None => {
            let _ = password::verify(req.password.clone(), dummy_hash().await.to_owned()).await;
            false
        }
    };
    let Some(user) = row.filter(|_| verified) else {
        rate_limit::record_failure(&state, &ip, &email).await;
        return Err(ApiError::Unauthorized);
    };
    let Some((role, org)) =
        resolve_access(&state, user.id, user.is_platform_admin, req.organization_id).await?
    else {
        rate_limit::record_failure(&state, &ip, &email).await;
        return Err(ApiError::Unauthorized);
    };
    rate_limit::reset(&state, &ip, &email).await;

    let client = client_of(&headers);
    let mut conn = state.db.acquire().await?;
    let (_, token) = refresh::issue(
        &mut conn,
        user.id,
        Uuid::now_v7(),
        org.as_ref().map(|o| o.id),
        client,
    )
    .await?;
    drop(conn);
    let me = MeResponse {
        id: user.id,
        name: user.name,
        email: user.email,
        role,
        organization: org,
    };
    token_response(&state, jar, client, me, token)
}

/// Exchange a refresh token for a new access token (rotates the refresh token).
#[utoipa::path(
    post, path = "/v1/auth/refresh", tag = "auth",
    request_body(content = RefreshRequest, description = "Mobile: token in body. Web: send `X-Client: web` and the cookie."),
    params(("x-client" = Option<String>, Header, description = "`web` or `mobile` (default)")),
    responses((status = 200, body = TokenResponse), (status = 401, body = crate::error::Problem))
)]
pub async fn refresh_session(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    body: Option<Json<RefreshRequest>>,
) -> Result<Response, ApiError> {
    let client = client_of(&headers);
    let presented = presented_token(client, &jar, body)?;

    let mut tx = state.db.begin().await?;
    let stored = refresh::find_for_update(&mut tx, &presented)
        .await?
        .ok_or(ApiError::Unauthorized)?;
    if stored.is_spent() {
        tracing::warn!(family = %stored.family_id, user = %stored.user_id, "refresh token reuse detected; revoking family");
        refresh::revoke_family(&mut tx, stored.family_id).await?;
        tx.commit().await?;
        return Err(ApiError::Unauthorized);
    }
    if stored.expires_at <= chrono::Utc::now() {
        return Err(ApiError::Unauthorized);
    }
    let user: Option<UserRow> =
        sqlx::query_as("SELECT id, name, email, is_platform_admin FROM auth_get_user($1)")
            .bind(stored.user_id)
            .fetch_optional(&mut *tx)
            .await?;
    let access = match &user {
        Some(u) => resolve_access(&state, u.id, u.is_platform_admin, stored.organization_id).await?,
        None => None,
    };
    let (Some(user), Some((role, org))) = (user, access) else {
        refresh::revoke_family(&mut tx, stored.family_id).await?;
        tx.commit().await?;
        return Err(ApiError::Unauthorized);
    };
    // A platform session must stay a platform session (and vice versa).
    if stored.organization_id.is_none() && role != Role::PlatformAdmin {
        return Err(ApiError::Unauthorized);
    }

    let (new_id, token) = refresh::issue(
        &mut tx,
        user.id,
        stored.family_id,
        stored.organization_id,
        stored.client(),
    )
    .await?;
    refresh::mark_rotated(&mut tx, stored.id, new_id).await?;
    tx.commit().await?;

    let me = MeResponse {
        id: user.id,
        name: user.name,
        email: user.email,
        role,
        organization: org,
    };
    token_response(&state, jar, stored.client(), me, token)
}

fn presented_token(
    client: Client,
    jar: &CookieJar,
    body: Option<Json<RefreshRequest>>,
) -> Result<String, ApiError> {
    let from_body = body.and_then(|Json(b)| b.refresh_token).filter(|t| !t.is_empty());
    let from_cookie = || {
        (client == Client::Web)
            .then(|| jar.get(REFRESH_COOKIE).map(|c| c.value().to_owned()))
            .flatten()
            .filter(|t| !t.is_empty())
    };
    from_body.or_else(from_cookie).ok_or(ApiError::Unauthorized)
}

/// Revoke the session (the whole refresh-token family). Idempotent.
#[utoipa::path(
    post, path = "/v1/auth/logout", tag = "auth",
    request_body = RefreshRequest,
    params(("x-client" = Option<String>, Header, description = "`web` or `mobile` (default)")),
    responses((status = 204))
)]
pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    body: Option<Json<RefreshRequest>>,
) -> Result<Response, ApiError> {
    let client = client_of(&headers);
    if let Ok(token) = presented_token(client, &jar, body) {
        let mut tx = state.db.begin().await?;
        if let Some(stored) = refresh::find_for_update(&mut tx, &token).await? {
            refresh::revoke_family(&mut tx, stored.family_id).await?;
        }
        tx.commit().await?;
    }
    let jar = if client == Client::Web {
        jar.add(clear_cookie(&state))
    } else {
        jar
    };
    Ok((jar, StatusCode::NO_CONTENT).into_response())
}

/// The signed-in user.
#[utoipa::path(
    get, path = "/v1/me", tag = "auth", security(("bearer" = [])),
    responses((status = 200, body = MeResponse), (status = 401, body = crate::error::Problem))
)]
pub async fn me(State(state): State<AppState>, auth: AuthUser) -> Result<Json<MeResponse>, ApiError> {
    let user: UserRow = sqlx::query_as("SELECT id, name, email, is_platform_admin FROM auth_get_user($1)")
        .bind(auth.user_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(ApiError::Unauthorized)?;
    let (role, organization) = resolve_access(&state, user.id, user.is_platform_admin, auth.org_id)
        .await?
        .ok_or(ApiError::Unauthorized)?;
    Ok(Json(MeResponse {
        id: user.id,
        name: user.name,
        email: user.email,
        role,
        organization,
    }))
}

/// Change the signed-in user's password; signs out every session.
#[utoipa::path(
    put, path = "/v1/me/password", tag = "auth", security(("bearer" = [])),
    request_body = ChangePasswordRequest,
    responses((status = 204), (status = 422, body = crate::error::Problem))
)]
pub async fn change_password(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<ChangePasswordRequest>,
) -> Result<StatusCode, ApiError> {
    password::validate("new_password", &req.new_password).map_err(|e| ApiError::Validation(vec![e]))?;
    let mut tx = db::as_user(&state.db, auth.user_id, auth.org_id).await?;
    let current: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(auth.user_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ApiError::Unauthorized)?;
    if !password::verify(req.current_password, current).await? {
        return Err(ApiError::Validation(vec![FieldError::new(
            "current_password",
            "Kata sandi saat ini salah",
        )]));
    }
    let hash = password::hash(req.new_password).await?;
    sqlx::query("UPDATE users SET password_hash = $2, updated_at = now() WHERE id = $1")
        .bind(auth.user_id)
        .bind(hash)
        .execute(&mut *tx)
        .await?;
    db::audit(
        &mut tx,
        db::AuditEntry {
            org: auth.org_id,
            actor: Some(auth.user_id),
            action: "user.password_changed",
            target_type: "user",
            target_id: Some(auth.user_id),
            metadata: serde_json::json!({}),
        },
    )
    .await?;
    tx.commit().await?;
    refresh::revoke_user(&state.db, auth.user_id, None).await?;
    Ok(StatusCode::NO_CONTENT)
}
