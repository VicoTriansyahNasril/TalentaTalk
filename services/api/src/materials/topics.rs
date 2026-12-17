//! `/v1/conversation-topics*` — topics for free conversation practice.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{Owner, SCOPE_SQL, Scope, TopicLevel, Visibility, begin};
use crate::{
    auth::extract::AuthUser,
    db::Tx,
    error::ApiError,
    pagination::{Page, clamp_limit, like_pattern},
    state::AppState,
    validate::{self, Errors},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/conversation-topics", get(list).post(create))
        .route(
            "/conversation-topics/{id}",
            get(detail).patch(update).delete(remove),
        )
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ConversationTopic {
    pub id: Uuid,
    pub scope: Scope,
    pub title: String,
    pub description: Option<String>,
    pub level: TopicLevel,
    pub created_at: DateTime<Utc>,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateConversationTopic {
    pub title: String,
    pub description: Option<String>,
    pub level: TopicLevel,
}

/// Omitted fields stay unchanged; an empty `description` clears it.
#[derive(Deserialize, ToSchema)]
pub struct UpdateConversationTopic {
    pub title: Option<String>,
    pub description: Option<String>,
    pub level: Option<TopicLevel>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TopicQuery {
    pub level: Option<TopicLevel>,
    /// Org admins: narrow to `organization` or `global` (default both).
    pub scope: Option<Scope>,
    /// Case-insensitive search in title and description.
    pub q: Option<String>,
    pub cursor: Option<Uuid>,
    /// 1–100, default 20.
    pub limit: Option<i64>,
}

pub(crate) fn select_sql() -> String {
    format!("SELECT id, {SCOPE_SQL} AS scope, title, description, level, created_at FROM conversation_topics")
}

async fn fetch_writable(tx: &mut Tx, owner: Owner, id: Uuid) -> Result<ConversationTopic, ApiError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE id = $1 AND organization_id IS NOT DISTINCT FROM $2 FOR UPDATE",
        select_sql()
    )))
    .bind(id)
    .bind(owner)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ApiError::NotFound)
}

fn validate_topic(title: &str, description: Option<&str>) -> Result<(String, Option<String>), ApiError> {
    let mut errors = Errors::default();
    let title = errors.check(validate::text("title", title, 150));
    let description = errors.check(validate::optional_text("description", description, 2000));
    errors.finish()?;
    match (title, description) {
        (Some(t), Some(d)) => Ok((t, d)),
        _ => Err(ApiError::Internal(anyhow::anyhow!("draft without errors"))),
    }
}

/// List conversation topics (org admin: own + global; platform admin: global).
#[utoipa::path(
    operation_id = "list_conversation_topics",
    get, path = "/v1/conversation-topics", tag = "materials", security(("bearer" = [])),
    params(TopicQuery),
    responses((status = 200, body = Page<ConversationTopic>), (status = 403, body = crate::error::Problem))
)]
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<TopicQuery>,
) -> Result<Json<Page<ConversationTopic>>, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let v = Visibility::for_admin(ctx.owner, q.scope);
    let limit = clamp_limit(q.limit);
    let rows: Vec<ConversationTopic> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE {}
           AND ($3::text IS NULL OR level = $3)
           AND ($4::text IS NULL OR title ILIKE $4 OR description ILIKE $4)
           AND ($5::uuid IS NULL OR id < $5)
         ORDER BY id DESC LIMIT $6",
        select_sql(),
        Visibility::sql(1, 2)
    )))
    .bind(v.org)
    .bind(v.global)
    .bind(q.level)
    .bind(like_pattern(q.q.as_deref()))
    .bind(q.cursor)
    .bind(limit + 1)
    .fetch_all(&mut *ctx.tx)
    .await?;
    ctx.commit().await?;
    Ok(Json(Page::from_rows(rows, limit, |r| r.id)))
}

/// Create a conversation topic (org admin: own organization; platform admin: global).
#[utoipa::path(
    operation_id = "create_conversation_topic",
    post, path = "/v1/conversation-topics", tag = "materials", security(("bearer" = [])),
    request_body = CreateConversationTopic,
    responses((status = 201, body = ConversationTopic), (status = 422, body = crate::error::Problem))
)]
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreateConversationTopic>,
) -> Result<(StatusCode, Json<ConversationTopic>), ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let (title, description) = validate_topic(&req.title, req.description.as_deref())?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO conversation_topics (id, organization_id, title, description, level)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(ctx.owner)
    .bind(&title)
    .bind(&description)
    .bind(req.level)
    .execute(&mut *ctx.tx)
    .await?;
    ctx.audit(
        "conversation_topic.created",
        "conversation_topic",
        Some(id),
        json!({ "title": title }),
    )
    .await?;
    let topic = fetch_writable(&mut ctx.tx, ctx.owner, id).await?;
    ctx.commit().await?;
    Ok((StatusCode::CREATED, Json(topic)))
}

/// One conversation topic (own or global).
#[utoipa::path(
    operation_id = "get_conversation_topic",
    get, path = "/v1/conversation-topics/{id}", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 200, body = ConversationTopic), (status = 404, body = crate::error::Problem))
)]
pub async fn detail(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<ConversationTopic>, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let v = Visibility::for_admin(ctx.owner, None);
    let topic = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE id = $1 AND {}",
        select_sql(),
        Visibility::sql(2, 3)
    )))
    .bind(id)
    .bind(v.org)
    .bind(v.global)
    .fetch_optional(&mut *ctx.tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    ctx.commit().await?;
    Ok(Json(topic))
}

/// Update a conversation topic the caller owns.
#[utoipa::path(
    operation_id = "update_conversation_topic",
    patch, path = "/v1/conversation-topics/{id}", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    request_body = UpdateConversationTopic,
    responses(
        (status = 200, body = ConversationTopic),
        (status = 404, body = crate::error::Problem),
        (status = 422, body = crate::error::Problem),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateConversationTopic>,
) -> Result<Json<ConversationTopic>, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let cur = fetch_writable(&mut ctx.tx, ctx.owner, id).await?;
    let (title, description) = validate_topic(
        req.title.as_deref().unwrap_or(&cur.title),
        req.description.as_deref().or(cur.description.as_deref()),
    )?;
    let level = req.level.unwrap_or(cur.level);
    sqlx::query(
        "UPDATE conversation_topics SET title = $2, description = $3, level = $4, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(&title)
    .bind(&description)
    .bind(level)
    .execute(&mut *ctx.tx)
    .await?;
    ctx.audit(
        "conversation_topic.updated",
        "conversation_topic",
        Some(id),
        json!({ "title": title }),
    )
    .await?;
    let topic = fetch_writable(&mut ctx.tx, ctx.owner, id).await?;
    ctx.commit().await?;
    Ok(Json(topic))
}

/// Delete a conversation topic the caller owns.
#[utoipa::path(
    operation_id = "delete_conversation_topic",
    delete, path = "/v1/conversation-topics/{id}", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = crate::error::Problem))
)]
pub async fn remove(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let cur = fetch_writable(&mut ctx.tx, ctx.owner, id).await?;
    sqlx::query("DELETE FROM conversation_topics WHERE id = $1")
        .bind(id)
        .execute(&mut *ctx.tx)
        .await?;
    ctx.audit(
        "conversation_topic.deleted",
        "conversation_topic",
        Some(id),
        json!({ "title": cur.title }),
    )
    .await?;
    ctx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
