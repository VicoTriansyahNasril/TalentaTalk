//! `/v1/pronunciation-items*` — phoneme, word and sentence practice items.

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{Ctx, Difficulty, PronunciationKind, SCOPE_SQL, Scope, Visibility, begin, import};
use crate::{
    auth::extract::AuthUser,
    db::Tx,
    error::{ApiError, is_unique_violation},
    pagination::{Page, clamp_limit, like_pattern},
    sheet,
    state::AppState,
    validate::{self, Errors},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/pronunciation-items", get(list).post(create))
        .route(
            "/pronunciation-items/import",
            post(import::import_pronunciation)
                .layer(DefaultBodyLimit::max(sheet::MAX_FILE_BYTES + 64 * 1024)),
        )
        .route(
            "/pronunciation-items/import/template",
            get(import::pronunciation_template),
        )
        .route(
            "/pronunciation-items/{id}",
            get(detail).patch(update).delete(remove),
        )
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct PronunciationItem {
    pub id: Uuid,
    pub scope: Scope,
    pub kind: PronunciationKind,
    /// Phoneme category (e.g. "æ") or contrast pair (e.g. "i-ɪ").
    pub category: String,
    pub text: String,
    pub ipa: String,
    pub meaning: Option<String>,
    pub definition: Option<String>,
    pub difficulty: Difficulty,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Deserialize, ToSchema)]
pub struct CreatePronunciationItem {
    pub kind: PronunciationKind,
    pub category: String,
    pub text: String,
    /// Target pronunciation in IPA (required).
    pub ipa: String,
    pub meaning: Option<String>,
    pub definition: Option<String>,
    /// Default `medium`.
    pub difficulty: Option<Difficulty>,
}

/// Omitted fields stay unchanged; an empty `meaning`/`definition` clears it.
#[derive(Deserialize, ToSchema)]
pub struct UpdatePronunciationItem {
    pub kind: Option<PronunciationKind>,
    pub category: Option<String>,
    pub text: Option<String>,
    pub ipa: Option<String>,
    pub meaning: Option<String>,
    pub definition: Option<String>,
    pub difficulty: Option<Difficulty>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PronunciationQuery {
    pub kind: Option<PronunciationKind>,
    /// Exact category match.
    pub category: Option<String>,
    /// Org admins: narrow to `organization` or `global` (default both).
    pub scope: Option<Scope>,
    /// Case-insensitive search in text, IPA and meaning.
    pub q: Option<String>,
    pub cursor: Option<Uuid>,
    /// 1–100, default 20.
    pub limit: Option<i64>,
}

/// Validated values of one item (shared by create, update and import).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub kind: PronunciationKind,
    pub category: String,
    pub text: String,
    pub ipa: String,
    pub meaning: Option<String>,
    pub definition: Option<String>,
    pub difficulty: Difficulty,
}

pub struct RawDraft<'a> {
    pub kind: PronunciationKind,
    pub category: &'a str,
    pub text: &'a str,
    pub ipa: &'a str,
    pub meaning: Option<&'a str>,
    pub definition: Option<&'a str>,
    pub difficulty: Difficulty,
}

impl RawDraft<'_> {
    pub fn validate(&self, errors: &mut Errors) -> Option<Draft> {
        let category = errors.check(validate::text("category", self.category, 50));
        let text = errors.check(validate::text("text", self.text, 500));
        let ipa = errors.check(validate::text("ipa", self.ipa, 500));
        let meaning = errors.check(validate::optional_text("meaning", self.meaning, 200));
        let definition = errors.check(validate::optional_text("definition", self.definition, 1000));
        Some(Draft {
            kind: self.kind,
            category: category?,
            text: text?,
            ipa: ipa?,
            meaning: meaning?,
            definition: definition?,
            difficulty: self.difficulty,
        })
    }
}

pub(super) fn select_sql() -> String {
    format!(
        "SELECT id, {SCOPE_SQL} AS scope, kind, category, text, ipa, meaning, definition, difficulty,
                created_at, updated_at
         FROM pronunciation_items"
    )
}

pub(super) fn duplicate(e: sqlx::Error) -> ApiError {
    if is_unique_violation(&e) {
        ApiError::Conflict("Teks dengan jenis yang sama sudah ada".into())
    } else {
        e.into()
    }
}

/// Inserts one validated item for `owner`; the id is generated here.
pub(super) async fn insert(tx: &mut Tx, owner: Option<Uuid>, d: &Draft) -> Result<Uuid, ApiError> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO pronunciation_items
            (id, organization_id, kind, category, text, ipa, meaning, definition, difficulty)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(owner)
    .bind(d.kind)
    .bind(&d.category)
    .bind(&d.text)
    .bind(&d.ipa)
    .bind(&d.meaning)
    .bind(&d.definition)
    .bind(d.difficulty)
    .execute(&mut **tx)
    .await
    .map_err(duplicate)?;
    Ok(id)
}

async fn fetch_visible(tx: &mut Tx, v: Visibility, id: Uuid) -> Result<PronunciationItem, ApiError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE id = $1 AND {}",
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

/// A row the caller may modify (own scope only), locked for the rest of the transaction.
async fn fetch_writable(ctx: &mut Ctx, id: Uuid) -> Result<PronunciationItem, ApiError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE id = $1 AND organization_id IS NOT DISTINCT FROM $2 FOR UPDATE",
        select_sql()
    )))
    .bind(id)
    .bind(ctx.owner)
    .fetch_optional(&mut *ctx.tx)
    .await?
    .ok_or(ApiError::NotFound)
}

/// List pronunciation items (org admin: own + global; platform admin: global).
#[utoipa::path(
    operation_id = "list_pronunciation_items",
    get, path = "/v1/pronunciation-items", tag = "materials", security(("bearer" = [])),
    params(PronunciationQuery),
    responses((status = 200, body = Page<PronunciationItem>), (status = 403, body = crate::error::Problem))
)]
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<PronunciationQuery>,
) -> Result<Json<Page<PronunciationItem>>, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let v = Visibility::for_admin(ctx.owner, q.scope);
    let limit = clamp_limit(q.limit);
    let category = q.category.as_deref().map(str::trim).filter(|c| !c.is_empty());
    let rows: Vec<PronunciationItem> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE {}
           AND ($3::text IS NULL OR kind = $3)
           AND ($4::text IS NULL OR category = $4)
           AND ($5::text IS NULL OR text ILIKE $5 OR ipa ILIKE $5 OR meaning ILIKE $5)
           AND ($6::uuid IS NULL OR id < $6)
         ORDER BY id DESC LIMIT $7",
        select_sql(),
        Visibility::sql(1, 2)
    )))
    .bind(v.org)
    .bind(v.global)
    .bind(q.kind)
    .bind(category)
    .bind(like_pattern(q.q.as_deref()))
    .bind(q.cursor)
    .bind(limit + 1)
    .fetch_all(&mut *ctx.tx)
    .await?;
    ctx.commit().await?;
    Ok(Json(Page::from_rows(rows, limit, |r| r.id)))
}

/// Create a pronunciation item (org admin: own organization; platform admin: global).
#[utoipa::path(
    operation_id = "create_pronunciation_item",
    post, path = "/v1/pronunciation-items", tag = "materials", security(("bearer" = [])),
    request_body = CreatePronunciationItem,
    responses(
        (status = 201, body = PronunciationItem),
        (status = 409, body = crate::error::Problem),
        (status = 422, body = crate::error::Problem),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreatePronunciationItem>,
) -> Result<(StatusCode, Json<PronunciationItem>), ApiError> {
    let mut errors = Errors::default();
    let draft = RawDraft {
        kind: req.kind,
        category: &req.category,
        text: &req.text,
        ipa: &req.ipa,
        meaning: req.meaning.as_deref(),
        definition: req.definition.as_deref(),
        difficulty: req.difficulty.unwrap_or(Difficulty::Medium),
    }
    .validate(&mut errors);
    let mut ctx = begin(&state, &auth).await?;
    errors.finish()?;
    let draft = draft.ok_or_else(|| ApiError::Internal(anyhow::anyhow!("draft without errors")))?;
    let id = insert(&mut ctx.tx, ctx.owner, &draft).await?;
    ctx.audit(
        "pronunciation_item.created",
        "pronunciation_item",
        Some(id),
        json!({ "kind": draft.kind, "text": draft.text }),
    )
    .await?;
    let item = fetch_writable(&mut ctx, id).await?;
    ctx.commit().await?;
    Ok((StatusCode::CREATED, Json(item)))
}

/// One pronunciation item (own or global).
#[utoipa::path(
    operation_id = "get_pronunciation_item",
    get, path = "/v1/pronunciation-items/{id}", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 200, body = PronunciationItem), (status = 404, body = crate::error::Problem))
)]
pub async fn detail(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<PronunciationItem>, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let item = fetch_visible(&mut ctx.tx, Visibility::for_admin(ctx.owner, None), id).await?;
    ctx.commit().await?;
    Ok(Json(item))
}

/// Update a pronunciation item the caller owns.
#[utoipa::path(
    operation_id = "update_pronunciation_item",
    patch, path = "/v1/pronunciation-items/{id}", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    request_body = UpdatePronunciationItem,
    responses(
        (status = 200, body = PronunciationItem),
        (status = 404, body = crate::error::Problem),
        (status = 409, body = crate::error::Problem),
        (status = 422, body = crate::error::Problem),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdatePronunciationItem>,
) -> Result<Json<PronunciationItem>, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let cur = fetch_writable(&mut ctx, id).await?;
    let mut errors = Errors::default();
    let draft = RawDraft {
        kind: req.kind.unwrap_or(cur.kind),
        category: req.category.as_deref().unwrap_or(&cur.category),
        text: req.text.as_deref().unwrap_or(&cur.text),
        ipa: req.ipa.as_deref().unwrap_or(&cur.ipa),
        meaning: req.meaning.as_deref().or(cur.meaning.as_deref()),
        definition: req.definition.as_deref().or(cur.definition.as_deref()),
        difficulty: req.difficulty.unwrap_or(cur.difficulty),
    }
    .validate(&mut errors);
    errors.finish()?;
    let d = draft.ok_or_else(|| ApiError::Internal(anyhow::anyhow!("draft without errors")))?;
    sqlx::query(
        "UPDATE pronunciation_items SET kind = $2, category = $3, text = $4, ipa = $5, meaning = $6,
                definition = $7, difficulty = $8, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(d.kind)
    .bind(&d.category)
    .bind(&d.text)
    .bind(&d.ipa)
    .bind(&d.meaning)
    .bind(&d.definition)
    .bind(d.difficulty)
    .execute(&mut *ctx.tx)
    .await
    .map_err(duplicate)?;
    ctx.audit(
        "pronunciation_item.updated",
        "pronunciation_item",
        Some(id),
        json!({ "kind": d.kind, "text": d.text }),
    )
    .await?;
    let item = fetch_writable(&mut ctx, id).await?;
    ctx.commit().await?;
    Ok(Json(item))
}

/// Delete a pronunciation item the caller owns.
#[utoipa::path(
    operation_id = "delete_pronunciation_item",
    delete, path = "/v1/pronunciation-items/{id}", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = crate::error::Problem))
)]
pub async fn remove(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let cur = fetch_writable(&mut ctx, id).await?;
    sqlx::query("DELETE FROM pronunciation_items WHERE id = $1")
        .bind(id)
        .execute(&mut *ctx.tx)
        .await?;
    ctx.audit(
        "pronunciation_item.deleted",
        "pronunciation_item",
        Some(id),
        json!({ "kind": cur.kind, "text": cur.text }),
    )
    .await?;
    ctx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
