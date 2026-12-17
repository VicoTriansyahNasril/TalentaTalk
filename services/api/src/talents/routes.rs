//! `/v1/talents*` — organization admins only, always inside the caller's organization
//! (explicit `organization_id` filters plus Postgres RLS).

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{email_conflict, import};
use crate::{
    auth::{extract::AuthUser, password, refresh},
    db::{self, AuditEntry, Tx},
    error::{ApiError, is_unique_violation},
    pagination::{Page, PageQuery},
    state::AppState,
    users::{self, NewMember},
    validate::{self, Errors},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/talents", get(list).post(create))
        .route(
            "/talents/import",
            // Room for the 5 MB file plus multipart framing; the handler enforces the exact cap.
            post(import::import).layer(DefaultBodyLimit::max(import::MAX_FILE_BYTES + 64 * 1024)),
        )
        .route("/talents/import/template", get(import::template))
        .route("/talents/{id}", get(detail).patch(update))
        .route("/talents/{id}/deactivate", post(deactivate))
        .route("/talents/{id}/activate", post(activate))
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct TalentSummary {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct TalentDetail {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub active: bool,
    pub created_at: DateTime<Utc>,
    /// Placement (pre-test) score, once taken.
    pub baseline_score: Option<f32>,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateTalent {
    pub name: String,
    pub email: String,
    /// Initial password (8–128 characters).
    pub password: String,
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateTalent {
    pub name: Option<String>,
    pub email: Option<String>,
}

const SELECT_TALENT: &str = "SELECT u.id, u.name, u.email, (m.disabled_at IS NULL) AS active, u.created_at,
        u.baseline_score
     FROM org_memberships m JOIN users u ON u.id = m.user_id
     WHERE m.organization_id = $1 AND m.role = 'talent'";

async fn fetch(tx: &mut Tx, org: Uuid, id: Uuid) -> Result<TalentDetail, ApiError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_TALENT} AND u.id = $2")))
        .bind(org)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(ApiError::NotFound)
}

async fn audit(
    tx: &mut Tx,
    auth: &AuthUser,
    org: Uuid,
    action: &str,
    id: Uuid,
    metadata: serde_json::Value,
) -> Result<(), ApiError> {
    db::audit(
        tx,
        AuditEntry {
            org: Some(org),
            actor: Some(auth.user_id),
            action,
            target_type: "user",
            target_id: Some(id),
            metadata,
        },
    )
    .await
    .map_err(Into::into)
}

/// List talents of the caller's organization (newest first; includes deactivated).
#[utoipa::path(
    operation_id = "list_talents",
    get, path = "/v1/talents", tag = "talents", security(("bearer" = [])),
    params(PageQuery),
    responses((status = 200, body = Page<TalentSummary>), (status = 403, body = crate::error::Problem))
)]
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(page): Query<PageQuery>,
) -> Result<Json<Page<TalentSummary>>, ApiError> {
    let org = auth.require_org_admin()?;
    let limit = page.limit();
    let mut tx = db::scoped(&state.db, &auth).await?;
    let rows: Vec<TalentSummary> = sqlx::query_as(
        "SELECT u.id, u.name, u.email, (m.disabled_at IS NULL) AS active, u.created_at
         FROM org_memberships m JOIN users u ON u.id = m.user_id
         WHERE m.organization_id = $1 AND m.role = 'talent'
           AND ($2::uuid IS NULL OR u.id < $2)
           AND ($3::text IS NULL OR u.name ILIKE $3 OR u.email ILIKE $3)
         ORDER BY u.id DESC LIMIT $4",
    )
    .bind(org)
    .bind(page.cursor)
    .bind(page.pattern())
    .bind(limit + 1)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(Page::from_rows(rows, limit, |t| t.id)))
}

/// Create a talent in the caller's organization.
#[utoipa::path(
    operation_id = "create_talent",
    post, path = "/v1/talents", tag = "talents", security(("bearer" = [])),
    request_body = CreateTalent,
    responses(
        (status = 201, body = TalentDetail),
        (status = 409, body = crate::error::Problem),
        (status = 422, body = crate::error::Problem),
        (status = 429, body = crate::error::Problem),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreateTalent>,
) -> Result<(StatusCode, Json<TalentDetail>), ApiError> {
    let org = auth.require_org_admin()?;
    let mut errors = Errors::default();
    let name = errors.check(validate::name("name", &req.name));
    let email = errors.check(validate::email("email", &req.email));
    errors.check(validate::password("password", &req.password));
    errors.finish()?;
    let (name, email) = (name.unwrap_or_default(), email.unwrap_or_default());
    email_conflict::check(&state, &auth).await?;
    let hash = password::hash(req.password).await?;

    let mut tx = db::scoped(&state.db, &auth).await?;
    if !email_conflict::own_org_emails(&mut tx, org, std::slice::from_ref(&email), None)
        .await?
        .is_empty()
    {
        return Err(ApiError::Conflict(email_conflict::OWN_ORG.into()));
    }
    let id = match users::create_member(
        &mut tx,
        NewMember {
            organization_id: org,
            role: "talent",
            name: &name,
            email: &email,
            password_hash: &hash,
        },
    )
    .await
    {
        Err(ApiError::Conflict(_)) => {
            return Err(email_conflict::unusable(&state, &auth, email_conflict::UNUSABLE).await);
        }
        other => other?,
    };
    audit(
        &mut tx,
        &auth,
        org,
        "talent.created",
        id,
        json!({ "email": email }),
    )
    .await?;
    let talent = fetch(&mut tx, org, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(talent)))
}

/// One talent of the caller's organization.
#[utoipa::path(
    operation_id = "get_talent",
    get, path = "/v1/talents/{id}", tag = "talents", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 200, body = TalentDetail), (status = 404, body = crate::error::Problem))
)]
pub async fn detail(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<TalentDetail>, ApiError> {
    let org = auth.require_org_admin()?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    let talent = fetch(&mut tx, org, id).await?;
    tx.commit().await?;
    Ok(Json(talent))
}

/// Update a talent's name or email.
#[utoipa::path(
    operation_id = "update_talent",
    patch, path = "/v1/talents/{id}", tag = "talents", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    request_body = UpdateTalent,
    responses(
        (status = 200, body = TalentDetail),
        (status = 404, body = crate::error::Problem),
        (status = 409, body = crate::error::Problem),
        (status = 429, body = crate::error::Problem),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateTalent>,
) -> Result<Json<TalentDetail>, ApiError> {
    let org = auth.require_org_admin()?;
    let mut errors = Errors::default();
    let name = req
        .name
        .as_deref()
        .and_then(|n| errors.check(validate::name("name", n)));
    let email = req
        .email
        .as_deref()
        .and_then(|e| errors.check(validate::email("email", e)));
    errors.finish()?;

    let mut tx = db::scoped(&state.db, &auth).await?;
    if let Some(email) = &email {
        email_conflict::check(&state, &auth).await?;
        if !email_conflict::own_org_emails(&mut tx, org, std::slice::from_ref(email), Some(id))
            .await?
            .is_empty()
        {
            return Err(ApiError::Conflict(email_conflict::OWN_ORG.into()));
        }
    }
    let updated = sqlx::query(
        "UPDATE users u SET name = coalesce($3, u.name), email = coalesce($4, u.email), updated_at = now()
         WHERE u.id = $2 AND EXISTS (
             SELECT 1 FROM org_memberships m
             WHERE m.user_id = u.id AND m.organization_id = $1 AND m.role = 'talent')",
    )
    .bind(org)
    .bind(id)
    .bind(&name)
    .bind(&email)
    .execute(&mut *tx)
    .await;
    let updated = match updated {
        Err(e) if is_unique_violation(&e) => {
            return Err(email_conflict::unusable(&state, &auth, email_conflict::UNUSABLE).await);
        }
        other => other?,
    };
    if updated.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    audit(
        &mut tx,
        &auth,
        org,
        "talent.updated",
        id,
        json!({ "name": name, "email": email }),
    )
    .await?;
    let talent = fetch(&mut tx, org, id).await?;
    tx.commit().await?;
    Ok(Json(talent))
}

async fn set_active(
    state: &AppState,
    auth: &AuthUser,
    id: Uuid,
    active: bool,
) -> Result<StatusCode, ApiError> {
    let org = auth.require_org_admin()?;
    let mut tx = db::scoped(&state.db, auth).await?;
    let updated = sqlx::query(
        "UPDATE org_memberships SET disabled_at = CASE WHEN $3 THEN NULL ELSE coalesce(disabled_at, now()) END
         WHERE organization_id = $1 AND user_id = $2 AND role = 'talent'",
    )
    .bind(org)
    .bind(id)
    .bind(active)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    let action = if active {
        "talent.activated"
    } else {
        "talent.deactivated"
    };
    audit(&mut tx, auth, org, action, id, json!({})).await?;
    tx.commit().await?;
    if !active {
        refresh::revoke_user(&state.db, id, Some(org)).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Deactivate a talent (blocks login and ends their sessions in this organization).
#[utoipa::path(
    operation_id = "deactivate_talent",
    post, path = "/v1/talents/{id}/deactivate", tag = "talents", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = crate::error::Problem))
)]
pub async fn deactivate(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    set_active(&state, &auth, id, false).await
}

/// Re-activate a talent.
#[utoipa::path(
    operation_id = "activate_talent",
    post, path = "/v1/talents/{id}/activate", tag = "talents", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = crate::error::Problem))
)]
pub async fn activate(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    set_active(&state, &auth, id, true).await
}
