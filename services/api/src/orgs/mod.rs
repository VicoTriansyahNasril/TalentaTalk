//! Platform administration: organizations and their administrators.
//! Every handler runs through `db::platform` (the audited cross-organization path).

use std::sync::LazyLock;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, patch, post},
};
use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::{extract::AuthUser, password},
    db::{self, AuditEntry},
    error::{ApiError, FieldError, is_unique_violation},
    pagination::{Page, PageQuery},
    state::AppState,
    users::{self, NewMember},
    validate::{self, Errors},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/organizations", get(list).post(create))
        .route("/organizations/{id}", patch(update))
        .route("/organizations/{id}/admins", post(create_admin))
}

static SLUG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9](?:[a-z0-9-]{1,48}[a-z0-9])$").unwrap());

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Organization {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub created_at: DateTime<Utc>,
    pub talent_count: i64,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateOrganization {
    pub name: String,
    /// 3–50 chars: lowercase letters, digits and hyphens.
    pub slug: String,
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateOrganization {
    pub name: Option<String>,
    pub slug: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateMember {
    pub name: String,
    pub email: String,
    pub password: String,
}

#[derive(Serialize, ToSchema)]
pub struct UserRef {
    pub id: Uuid,
    pub name: String,
    pub email: String,
}

fn slug(raw: &str) -> Result<String, FieldError> {
    let slug = raw.trim().to_owned();
    if SLUG.is_match(&slug) {
        Ok(slug)
    } else {
        Err(FieldError::new(
            "slug",
            "3–50 karakter: huruf kecil, angka, dan tanda hubung",
        ))
    }
}

const SELECT_ORG: &str = "SELECT o.id, o.name, o.slug, o.created_at,
        (SELECT count(*) FROM org_memberships m
          WHERE m.organization_id = o.id AND m.role = 'talent') AS talent_count
     FROM organizations o";

fn map_slug_conflict(e: sqlx::Error) -> ApiError {
    if is_unique_violation(&e) {
        ApiError::Conflict("Slug sudah dipakai".into())
    } else {
        e.into()
    }
}

/// List organizations (platform admin).
#[utoipa::path(
    operation_id = "list_organizations",
    get, path = "/v1/organizations", tag = "organizations", security(("bearer" = [])),
    params(PageQuery),
    responses((status = 200, body = Page<Organization>), (status = 403, body = crate::error::Problem))
)]
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(page): Query<PageQuery>,
) -> Result<Json<Page<Organization>>, ApiError> {
    auth.require_platform_admin()?;
    let limit = page.limit();
    let mut tx = db::platform(&state.db, Some(auth.user_id)).await?;
    let rows: Vec<Organization> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_ORG}
         WHERE ($1::uuid IS NULL OR o.id < $1)
           AND ($2::text IS NULL OR o.name ILIKE $2 OR o.slug ILIKE $2)
         ORDER BY o.id DESC LIMIT $3"
    )))
    .bind(page.cursor)
    .bind(page.pattern())
    .bind(limit + 1)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(Page::from_rows(rows, limit, |o| o.id)))
}

/// Create an organization (platform admin).
#[utoipa::path(
    operation_id = "create_organization",
    post, path = "/v1/organizations", tag = "organizations", security(("bearer" = [])),
    request_body = CreateOrganization,
    responses(
        (status = 201, body = Organization),
        (status = 409, body = crate::error::Problem),
        (status = 422, body = crate::error::Problem),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreateOrganization>,
) -> Result<(StatusCode, Json<Organization>), ApiError> {
    auth.require_platform_admin()?;
    let mut errors = Errors::default();
    let name = errors.check(validate::name("name", &req.name));
    let slug = errors.check(slug(&req.slug));
    errors.finish()?;
    let (name, slug) = (name.unwrap_or_default(), slug.unwrap_or_default());

    let id = Uuid::now_v7();
    let mut tx = db::platform(&state.db, Some(auth.user_id)).await?;
    sqlx::query("INSERT INTO organizations (id, name, slug) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(&name)
        .bind(&slug)
        .execute(&mut *tx)
        .await
        .map_err(map_slug_conflict)?;
    db::audit(
        &mut tx,
        AuditEntry {
            org: Some(id),
            actor: Some(auth.user_id),
            action: "organization.created",
            target_type: "organization",
            target_id: Some(id),
            metadata: json!({ "name": name, "slug": slug }),
        },
    )
    .await?;
    let org = fetch_org(&mut tx, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(org)))
}

async fn fetch_org(tx: &mut db::Tx, id: Uuid) -> Result<Organization, ApiError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_ORG} WHERE o.id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(ApiError::NotFound)
}

/// Rename an organization or change its slug (platform admin).
#[utoipa::path(
    operation_id = "update_organization",
    patch, path = "/v1/organizations/{id}", tag = "organizations", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    request_body = UpdateOrganization,
    responses((status = 200, body = Organization), (status = 404, body = crate::error::Problem))
)]
pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateOrganization>,
) -> Result<Json<Organization>, ApiError> {
    auth.require_platform_admin()?;
    let mut errors = Errors::default();
    let name = req
        .name
        .as_deref()
        .and_then(|n| errors.check(validate::name("name", n)));
    let slug = req.slug.as_deref().and_then(|s| errors.check(slug(s)));
    errors.finish()?;

    let mut tx = db::platform(&state.db, Some(auth.user_id)).await?;
    let updated = sqlx::query(
        "UPDATE organizations SET name = coalesce($2, name), slug = coalesce($3, slug), updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(&name)
    .bind(&slug)
    .execute(&mut *tx)
    .await
    .map_err(map_slug_conflict)?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    db::audit(
        &mut tx,
        AuditEntry {
            org: Some(id),
            actor: Some(auth.user_id),
            action: "organization.updated",
            target_type: "organization",
            target_id: Some(id),
            metadata: json!({ "name": name, "slug": slug }),
        },
    )
    .await?;
    let org = fetch_org(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(org))
}

/// Create an administrator for an organization (platform admin).
#[utoipa::path(
    operation_id = "create_org_admin",
    post, path = "/v1/organizations/{id}/admins", tag = "organizations", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    request_body = CreateMember,
    responses(
        (status = 201, body = UserRef),
        (status = 404, body = crate::error::Problem),
        (status = 409, body = crate::error::Problem),
    )
)]
pub async fn create_admin(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(org_id): Path<Uuid>,
    Json(req): Json<CreateMember>,
) -> Result<(StatusCode, Json<UserRef>), ApiError> {
    auth.require_platform_admin()?;
    let mut errors = Errors::default();
    let name = errors.check(validate::name("name", &req.name));
    let email = errors.check(validate::email("email", &req.email));
    errors.check(validate::password("password", &req.password));
    errors.finish()?;
    let (name, email) = (name.unwrap_or_default(), email.unwrap_or_default());
    let hash = password::hash(req.password).await?;

    let mut tx = db::platform(&state.db, Some(auth.user_id)).await?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM organizations WHERE id = $1)")
        .bind(org_id)
        .fetch_one(&mut *tx)
        .await?;
    if !exists {
        return Err(ApiError::NotFound);
    }
    let id = users::create_member(
        &mut tx,
        NewMember {
            organization_id: org_id,
            role: "org_admin",
            name: &name,
            email: &email,
            password_hash: &hash,
        },
    )
    .await?;
    db::audit(
        &mut tx,
        AuditEntry {
            org: Some(org_id),
            actor: Some(auth.user_id),
            action: "org_admin.created",
            target_type: "user",
            target_id: Some(id),
            metadata: json!({ "email": email }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(UserRef { id, name, email })))
}

/// `talentatalk-api create-platform-admin`: idempotent bootstrap of the first platform admin.
pub async fn create_platform_admin(
    pool: &sqlx::PgPool,
    name: &str,
    email: &str,
    pw: &str,
) -> anyhow::Result<bool> {
    let email = validate::email("email", email).map_err(|e| anyhow::anyhow!("{}: {}", e.field, e.message))?;
    let name = validate::name("name", name).map_err(|e| anyhow::anyhow!("{}: {}", e.field, e.message))?;
    validate::password("password", pw).map_err(|e| anyhow::anyhow!("{}: {}", e.field, e.message))?;
    let mut tx = db::platform(pool, None).await?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE email = $1)")
        .bind(&email)
        .fetch_one(&mut *tx)
        .await?;
    if exists {
        return Ok(false);
    }
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO users (id, email, name, password_hash, is_platform_admin) VALUES ($1, $2, $3, $4, true)",
    )
    .bind(id)
    .bind(&email)
    .bind(&name)
    .bind(password::hash(pw.to_owned()).await?)
    .execute(&mut *tx)
    .await?;
    db::audit(
        &mut tx,
        AuditEntry {
            org: None,
            actor: None,
            action: "platform_admin.bootstrapped",
            target_type: "user",
            target_id: Some(id),
            metadata: json!({ "email": email }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}
