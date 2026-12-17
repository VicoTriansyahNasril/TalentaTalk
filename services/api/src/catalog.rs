//! `/v1/catalog/*` — read-only learning content for any signed-in user (talents use it from
//! the mobile app). Shows the caller's own organization's content plus global content; the
//! explicit predicate below and RLS (`db::scoped`) both enforce that.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::get,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    auth::extract::AuthUser,
    db,
    error::ApiError,
    materials::{
        PronunciationKind, TopicLevel,
        exams::{self, ExamSet, ExamSetDetail},
        pronunciation::{self, PronunciationItem},
        topics::{self, ConversationTopic},
    },
    pagination::{Page, clamp_limit},
    state::AppState,
};

/// Own organization (`$1`, may be NULL) or global.
const VISIBLE: &str = "(organization_id IS NULL OR organization_id = $1::uuid)";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/catalog/pronunciation/categories", get(categories))
        .route("/catalog/pronunciation", get(pronunciation_items))
        .route("/catalog/exam-sets", get(exam_sets))
        .route("/catalog/exam-sets/{id}", get(exam_set))
        .route("/catalog/conversation-topics", get(conversation_topics))
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct CategorySummary {
    pub kind: PronunciationKind,
    pub category: String,
    pub item_count: i64,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CategoryQuery {
    pub kind: Option<PronunciationKind>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CatalogPronunciationQuery {
    pub kind: Option<PronunciationKind>,
    /// Exact category match.
    pub category: Option<String>,
    /// Id of the last item of the previous page (oldest first).
    pub cursor: Option<Uuid>,
    /// 1–100, default 20.
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CatalogTopicQuery {
    pub level: Option<TopicLevel>,
}

/// Pronunciation categories with their item counts, sorted by kind then category.
#[utoipa::path(
    operation_id = "list_catalog_pronunciation_categories",
    get, path = "/v1/catalog/pronunciation/categories", tag = "catalog", security(("bearer" = [])),
    params(CategoryQuery),
    responses((status = 200, body = Vec<CategorySummary>))
)]
pub async fn categories(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<CategoryQuery>,
) -> Result<Json<Vec<CategorySummary>>, ApiError> {
    let mut tx = db::scoped(&state.db, &auth).await?;
    let rows: Vec<CategorySummary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT kind, category, count(*) AS item_count FROM pronunciation_items
         WHERE {VISIBLE} AND ($2::text IS NULL OR kind = $2)
         GROUP BY kind, category
         ORDER BY array_position(ARRAY['phoneme', 'word', 'sentence'], kind), category"
    )))
    .bind(auth.org_id)
    .bind(q.kind)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Pronunciation items for practice, oldest first (`cursor` = last id seen).
#[utoipa::path(
    operation_id = "list_catalog_pronunciation_items",
    get, path = "/v1/catalog/pronunciation", tag = "catalog", security(("bearer" = [])),
    params(CatalogPronunciationQuery),
    responses((status = 200, body = Page<PronunciationItem>))
)]
pub async fn pronunciation_items(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<CatalogPronunciationQuery>,
) -> Result<Json<Page<PronunciationItem>>, ApiError> {
    let limit = clamp_limit(q.limit);
    let category = q.category.as_deref().map(str::trim).filter(|c| !c.is_empty());
    let mut tx = db::scoped(&state.db, &auth).await?;
    let rows: Vec<PronunciationItem> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE {VISIBLE}
           AND ($2::text IS NULL OR kind = $2)
           AND ($3::text IS NULL OR category = $3)
           AND ($4::uuid IS NULL OR id > $4)
         ORDER BY id LIMIT $5",
        pronunciation::select_sql()
    )))
    .bind(auth.org_id)
    .bind(q.kind)
    .bind(category)
    .bind(q.cursor)
    .bind(limit + 1)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(Page::from_rows(rows, limit, |r| r.id)))
}

/// Active exam sets that have at least one item.
#[utoipa::path(
    operation_id = "list_catalog_exam_sets",
    get, path = "/v1/catalog/exam-sets", tag = "catalog", security(("bearer" = [])),
    responses((status = 200, body = Vec<ExamSet>))
)]
pub async fn exam_sets(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ExamSet>>, ApiError> {
    let mut tx = db::scoped(&state.db, &auth).await?;
    let rows: Vec<ExamSet> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE {VISIBLE} AND s.active
           AND EXISTS (SELECT 1 FROM exam_items i WHERE i.exam_set_id = s.id)
         ORDER BY s.category, s.title, s.id",
        exams::select_sql()
    )))
    .bind(auth.org_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// One active exam set with its ordered items (404 when inactive or not visible).
#[utoipa::path(
    operation_id = "get_catalog_exam_set",
    get, path = "/v1/catalog/exam-sets/{id}", tag = "catalog", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 200, body = ExamSetDetail), (status = 404, body = crate::error::Problem))
)]
pub async fn exam_set(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<ExamSetDetail>, ApiError> {
    let mut tx = db::scoped(&state.db, &auth).await?;
    let set: ExamSet = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE {VISIBLE} AND s.active AND s.id = $2",
        exams::select_sql()
    )))
    .bind(auth.org_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    let items = exams::items(&mut tx, set.id).await?;
    tx.commit().await?;
    Ok(Json(ExamSetDetail { set, items }))
}

/// Conversation topics, easiest level first.
#[utoipa::path(
    operation_id = "list_catalog_conversation_topics",
    get, path = "/v1/catalog/conversation-topics", tag = "catalog", security(("bearer" = [])),
    params(CatalogTopicQuery),
    responses((status = 200, body = Vec<ConversationTopic>))
)]
pub async fn conversation_topics(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<CatalogTopicQuery>,
) -> Result<Json<Vec<ConversationTopic>>, ApiError> {
    let mut tx = db::scoped(&state.db, &auth).await?;
    let rows: Vec<ConversationTopic> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE {VISIBLE} AND ($2::text IS NULL OR level = $2)
         ORDER BY array_position(ARRAY['beginner', 'intermediate', 'advanced'], level), title, id",
        topics::select_sql()
    )))
    .bind(auth.org_id)
    .bind(q.level)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}
