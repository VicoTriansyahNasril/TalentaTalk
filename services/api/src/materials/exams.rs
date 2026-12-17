//! `/v1/exam-sets*` — exam sets with ordered exam items (sentence + IPA).

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    routing::{get, patch, post, put},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{Ctx, List, Owner, ReorderRequest, SCOPE_SQL, Scope, Visibility, begin, import};
use crate::{
    auth::extract::AuthUser,
    db::Tx,
    error::ApiError,
    pagination::{Page, clamp_limit, like_pattern},
    sheet,
    state::AppState,
    validate::{self, Errors},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/exam-sets", get(list).post(create))
        .route("/exam-sets/import/template", get(import::exam_items_template))
        .route("/exam-sets/{id}", get(detail).patch(update).delete(remove))
        .route("/exam-sets/{id}/items", post(add_item))
        .route(
            "/exam-sets/{id}/items/import",
            post(import::import_exam_items).layer(DefaultBodyLimit::max(sheet::MAX_FILE_BYTES + 64 * 1024)),
        )
        .route("/exam-sets/{id}/items/order", put(reorder_items))
        .route(
            "/exam-sets/{id}/items/{item_id}",
            patch(update_item).delete(remove_item),
        )
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ExamSet {
    pub id: Uuid,
    pub scope: Scope,
    pub category: String,
    pub title: String,
    pub active: bool,
    pub item_count: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExamSetDetail {
    #[serde(flatten)]
    pub set: ExamSet,
    /// Ordered by `position`.
    pub items: Vec<ExamItem>,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ExamItem {
    pub id: Uuid,
    pub sentence: String,
    pub ipa: String,
    /// 1-based, dense within the set.
    pub position: i32,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateExamSet {
    pub category: String,
    pub title: String,
    /// Default `true`.
    pub active: Option<bool>,
}

/// Omitted fields stay unchanged.
#[derive(Deserialize, ToSchema)]
pub struct UpdateExamSet {
    pub category: Option<String>,
    pub title: Option<String>,
    pub active: Option<bool>,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateExamItem {
    pub sentence: String,
    /// Target pronunciation in IPA (required).
    pub ipa: String,
}

/// Omitted fields stay unchanged.
#[derive(Deserialize, ToSchema)]
pub struct UpdateExamItem {
    pub sentence: Option<String>,
    pub ipa: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExamSetQuery {
    /// Case-insensitive search in title and category.
    pub q: Option<String>,
    /// Org admins: narrow to `organization` or `global` (default both).
    pub scope: Option<Scope>,
    pub cursor: Option<Uuid>,
    /// 1–100, default 20.
    pub limit: Option<i64>,
}

/// Validated exam item values (shared with the importer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemDraft {
    pub sentence: String,
    pub ipa: String,
}

impl ItemDraft {
    pub fn validate(sentence: &str, ipa: &str, errors: &mut Errors) -> Option<Self> {
        let sentence = errors.check(validate::text("sentence", sentence, 500));
        let ipa = errors.check(validate::text("ipa", ipa, 500));
        Some(Self {
            sentence: sentence?,
            ipa: ipa?,
        })
    }
}

pub(crate) fn select_sql() -> String {
    format!(
        "SELECT s.id, {SCOPE_SQL} AS scope, s.category, s.title, s.active,
                (SELECT count(*) FROM exam_items i WHERE i.exam_set_id = s.id) AS item_count,
                s.created_at
         FROM exam_sets s"
    )
}

/// The ordered item list of one set.
pub(super) fn item_list(set_id: Uuid) -> List {
    List {
        table: "exam_items",
        filter: "exam_set_id = $1",
        key: Some(set_id),
    }
}

pub(crate) async fn items(tx: &mut Tx, set_id: Uuid) -> Result<Vec<ExamItem>, ApiError> {
    Ok(sqlx::query_as(
        "SELECT id, sentence, ipa, position FROM exam_items WHERE exam_set_id = $1 ORDER BY position",
    )
    .bind(set_id)
    .fetch_all(&mut **tx)
    .await?)
}

pub(super) async fn fetch_visible(tx: &mut Tx, v: Visibility, id: Uuid) -> Result<ExamSet, ApiError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE s.id = $1 AND {}",
        select_sql(),
        Visibility::sql(2, 3)
    )))
    .bind(id)
    .bind(v.org)
    .bind(v.global)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ApiError::NotFound)
}

/// A set the caller may modify (own scope only, else 404).
pub(super) async fn fetch_writable(tx: &mut Tx, owner: Owner, id: Uuid) -> Result<ExamSet, ApiError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE s.id = $1 AND s.organization_id IS NOT DISTINCT FROM $2",
        select_sql()
    )))
    .bind(id)
    .bind(owner)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ApiError::NotFound)
}

async fn detail_of(tx: &mut Tx, set: ExamSet) -> Result<ExamSetDetail, ApiError> {
    let items = items(tx, set.id).await?;
    Ok(ExamSetDetail { set, items })
}

/// Opens the caller's transaction, takes the set's item-list lock and checks the set is
/// writable. The lock comes first on every path that touches a set's items (including deleting
/// the set), so those transactions serialize without row-lock deadlocks.
pub(super) async fn begin_items(state: &AppState, auth: &AuthUser, set_id: Uuid) -> Result<Ctx, ApiError> {
    let mut ctx = begin(state, auth).await?;
    item_list(set_id).lock(&mut ctx.tx).await?;
    fetch_writable(&mut ctx.tx, ctx.owner, set_id).await?;
    Ok(ctx)
}

/// Appends validated items to a set (list lock held); returns their ids.
pub(super) async fn append_items(
    tx: &mut Tx,
    set_id: Uuid,
    drafts: &[ItemDraft],
) -> Result<Vec<Uuid>, ApiError> {
    let mut position = item_list(set_id).next_position(tx).await?;
    let mut ids = Vec::with_capacity(drafts.len());
    for d in drafts {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO exam_items (id, exam_set_id, sentence, ipa, position) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(set_id)
        .bind(&d.sentence)
        .bind(&d.ipa)
        .bind(position)
        .execute(&mut **tx)
        .await?;
        ids.push(id);
        position += 1;
    }
    Ok(ids)
}

fn validated<T>(draft: Option<T>, errors: Errors) -> Result<T, ApiError> {
    errors.finish()?;
    draft.ok_or_else(|| ApiError::Internal(anyhow::anyhow!("draft without errors")))
}

/// List exam sets (org admin: own + global; platform admin: global).
#[utoipa::path(
    operation_id = "list_exam_sets",
    get, path = "/v1/exam-sets", tag = "materials", security(("bearer" = [])),
    params(ExamSetQuery),
    responses((status = 200, body = Page<ExamSet>), (status = 403, body = crate::error::Problem))
)]
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<ExamSetQuery>,
) -> Result<Json<Page<ExamSet>>, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let v = Visibility::for_admin(ctx.owner, q.scope);
    let limit = clamp_limit(q.limit);
    let rows: Vec<ExamSet> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE {}
           AND ($3::text IS NULL OR s.title ILIKE $3 OR s.category ILIKE $3)
           AND ($4::uuid IS NULL OR s.id < $4)
         ORDER BY s.id DESC LIMIT $5",
        select_sql(),
        Visibility::sql(1, 2)
    )))
    .bind(v.org)
    .bind(v.global)
    .bind(like_pattern(q.q.as_deref()))
    .bind(q.cursor)
    .bind(limit + 1)
    .fetch_all(&mut *ctx.tx)
    .await?;
    ctx.commit().await?;
    Ok(Json(Page::from_rows(rows, limit, |r| r.id)))
}

/// Create an exam set (org admin: own organization; platform admin: global).
#[utoipa::path(
    operation_id = "create_exam_set",
    post, path = "/v1/exam-sets", tag = "materials", security(("bearer" = [])),
    request_body = CreateExamSet,
    responses((status = 201, body = ExamSetDetail), (status = 422, body = crate::error::Problem))
)]
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreateExamSet>,
) -> Result<(StatusCode, Json<ExamSetDetail>), ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let mut errors = Errors::default();
    let category = errors.check(validate::text("category", &req.category, 50));
    let title = errors.check(validate::text("title", &req.title, 150));
    errors.finish()?;
    let (Some(category), Some(title)) = (category, title) else {
        return Err(ApiError::Internal(anyhow::anyhow!("draft without errors")));
    };
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO exam_sets (id, organization_id, category, title, active) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(ctx.owner)
    .bind(&category)
    .bind(&title)
    .bind(req.active.unwrap_or(true))
    .execute(&mut *ctx.tx)
    .await?;
    ctx.audit(
        "exam_set.created",
        "exam_set",
        Some(id),
        json!({ "title": title }),
    )
    .await?;
    let set = fetch_writable(&mut ctx.tx, ctx.owner, id).await?;
    let detail = detail_of(&mut ctx.tx, set).await?;
    ctx.commit().await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

/// One exam set with its ordered items (own or global).
#[utoipa::path(
    operation_id = "get_exam_set",
    get, path = "/v1/exam-sets/{id}", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 200, body = ExamSetDetail), (status = 404, body = crate::error::Problem))
)]
pub async fn detail(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<ExamSetDetail>, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let set = fetch_visible(&mut ctx.tx, Visibility::for_admin(ctx.owner, None), id).await?;
    let detail = detail_of(&mut ctx.tx, set).await?;
    ctx.commit().await?;
    Ok(Json(detail))
}

/// Update an exam set the caller owns (`active` toggles it).
#[utoipa::path(
    operation_id = "update_exam_set",
    patch, path = "/v1/exam-sets/{id}", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    request_body = UpdateExamSet,
    responses(
        (status = 200, body = ExamSetDetail),
        (status = 404, body = crate::error::Problem),
        (status = 422, body = crate::error::Problem),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateExamSet>,
) -> Result<Json<ExamSetDetail>, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let cur = fetch_writable(&mut ctx.tx, ctx.owner, id).await?;
    let mut errors = Errors::default();
    let category = errors.check(validate::text(
        "category",
        req.category.as_deref().unwrap_or(&cur.category),
        50,
    ));
    let title = errors.check(validate::text(
        "title",
        req.title.as_deref().unwrap_or(&cur.title),
        150,
    ));
    errors.finish()?;
    let (Some(category), Some(title)) = (category, title) else {
        return Err(ApiError::Internal(anyhow::anyhow!("draft without errors")));
    };
    let active = req.active.unwrap_or(cur.active);
    sqlx::query(
        "UPDATE exam_sets SET category = $2, title = $3, active = $4, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(&category)
    .bind(&title)
    .bind(active)
    .execute(&mut *ctx.tx)
    .await?;
    ctx.audit(
        "exam_set.updated",
        "exam_set",
        Some(id),
        json!({ "title": title, "active": active }),
    )
    .await?;
    let set = fetch_writable(&mut ctx.tx, ctx.owner, id).await?;
    let detail = detail_of(&mut ctx.tx, set).await?;
    ctx.commit().await?;
    Ok(Json(detail))
}

/// Delete an exam set the caller owns, with its items.
#[utoipa::path(
    operation_id = "delete_exam_set",
    delete, path = "/v1/exam-sets/{id}", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = crate::error::Problem))
)]
pub async fn remove(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let mut ctx = begin_items(&state, &auth, id).await?;
    let cur = fetch_writable(&mut ctx.tx, ctx.owner, id).await?;
    sqlx::query("DELETE FROM exam_sets WHERE id = $1")
        .bind(id)
        .execute(&mut *ctx.tx)
        .await?;
    ctx.audit(
        "exam_set.deleted",
        "exam_set",
        Some(id),
        json!({ "title": cur.title, "item_count": cur.item_count }),
    )
    .await?;
    ctx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Append an item to an exam set the caller owns.
#[utoipa::path(
    operation_id = "create_exam_item",
    post, path = "/v1/exam-sets/{id}/items", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    request_body = CreateExamItem,
    responses(
        (status = 201, body = ExamItem),
        (status = 404, body = crate::error::Problem),
        (status = 422, body = crate::error::Problem),
    )
)]
pub async fn add_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<CreateExamItem>,
) -> Result<(StatusCode, Json<ExamItem>), ApiError> {
    let mut errors = Errors::default();
    let draft = ItemDraft::validate(&req.sentence, &req.ipa, &mut errors);
    let mut ctx = begin_items(&state, &auth, id).await?;
    let draft = validated(draft, errors)?;
    let item_id = append_items(&mut ctx.tx, id, std::slice::from_ref(&draft)).await?[0];
    ctx.audit(
        "exam_item.created",
        "exam_item",
        Some(item_id),
        json!({ "exam_set_id": id }),
    )
    .await?;
    let item = fetch_item(&mut ctx.tx, id, item_id).await?;
    ctx.commit().await?;
    Ok((StatusCode::CREATED, Json(item)))
}

async fn fetch_item(tx: &mut Tx, set_id: Uuid, item_id: Uuid) -> Result<ExamItem, ApiError> {
    sqlx::query_as("SELECT id, sentence, ipa, position FROM exam_items WHERE id = $1 AND exam_set_id = $2")
        .bind(item_id)
        .bind(set_id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(ApiError::NotFound)
}

/// Update an item of an exam set the caller owns.
#[utoipa::path(
    operation_id = "update_exam_item",
    patch, path = "/v1/exam-sets/{id}/items/{item_id}", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path), ("item_id" = Uuid, Path)),
    request_body = UpdateExamItem,
    responses(
        (status = 200, body = ExamItem),
        (status = 404, body = crate::error::Problem),
        (status = 422, body = crate::error::Problem),
    )
)]
pub async fn update_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateExamItem>,
) -> Result<Json<ExamItem>, ApiError> {
    let mut ctx = begin_items(&state, &auth, id).await?;
    let cur = fetch_item(&mut ctx.tx, id, item_id).await?;
    let mut errors = Errors::default();
    let draft = ItemDraft::validate(
        req.sentence.as_deref().unwrap_or(&cur.sentence),
        req.ipa.as_deref().unwrap_or(&cur.ipa),
        &mut errors,
    );
    let d = validated(draft, errors)?;
    sqlx::query("UPDATE exam_items SET sentence = $2, ipa = $3, updated_at = now() WHERE id = $1")
        .bind(item_id)
        .bind(&d.sentence)
        .bind(&d.ipa)
        .execute(&mut *ctx.tx)
        .await?;
    ctx.audit(
        "exam_item.updated",
        "exam_item",
        Some(item_id),
        json!({ "exam_set_id": id }),
    )
    .await?;
    let item = fetch_item(&mut ctx.tx, id, item_id).await?;
    ctx.commit().await?;
    Ok(Json(item))
}

/// Delete an item; later items move up so positions stay 1..n.
#[utoipa::path(
    operation_id = "delete_exam_item",
    delete, path = "/v1/exam-sets/{id}/items/{item_id}", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path), ("item_id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = crate::error::Problem))
)]
pub async fn remove_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let mut ctx = begin_items(&state, &auth, id).await?;
    let cur = fetch_item(&mut ctx.tx, id, item_id).await?;
    sqlx::query("DELETE FROM exam_items WHERE id = $1")
        .bind(item_id)
        .execute(&mut *ctx.tx)
        .await?;
    item_list(id).compact(&mut ctx.tx, cur.position).await?;
    ctx.audit(
        "exam_item.deleted",
        "exam_item",
        Some(item_id),
        json!({ "exam_set_id": id, "position": cur.position }),
    )
    .await?;
    ctx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Reorder all items of a set. `ids` must list every current item exactly once (else 409).
#[utoipa::path(
    operation_id = "reorder_exam_items",
    put, path = "/v1/exam-sets/{id}/items/order", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    request_body = ReorderRequest,
    responses(
        (status = 200, body = ExamSetDetail),
        (status = 404, body = crate::error::Problem),
        (status = 409, body = crate::error::Problem),
    )
)]
pub async fn reorder_items(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<ReorderRequest>,
) -> Result<Json<ExamSetDetail>, ApiError> {
    let mut ctx = begin_items(&state, &auth, id).await?;
    item_list(id).reorder(&mut ctx.tx, &req.ids).await?;
    ctx.audit(
        "exam_items.reordered",
        "exam_set",
        Some(id),
        json!({ "count": req.ids.len() }),
    )
    .await?;
    let set = fetch_writable(&mut ctx.tx, ctx.owner, id).await?;
    let detail = detail_of(&mut ctx.tx, set).await?;
    ctx.commit().await?;
    Ok(Json(detail))
}
