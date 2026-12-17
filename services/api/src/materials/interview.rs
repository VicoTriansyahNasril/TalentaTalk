//! `/v1/interview-questions*` — one ordered question list per owner (each organization, plus
//! one global list).

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    routing::{get, patch, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{List, Owner, ReorderRequest, SCOPE_SQL, Scope, begin, import};
use crate::{
    auth::extract::AuthUser,
    db::Tx,
    error::ApiError,
    sheet,
    state::AppState,
    validate::{self, Errors},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/interview-questions", get(list).post(create))
        .route(
            "/interview-questions/import",
            post(import::import_questions).layer(DefaultBodyLimit::max(sheet::MAX_FILE_BYTES + 64 * 1024)),
        )
        .route(
            "/interview-questions/import/template",
            get(import::questions_template),
        )
        .route("/interview-questions/order", put(reorder))
        .route("/interview-questions/{id}", patch(update).delete(remove))
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct InterviewQuestion {
    pub id: Uuid,
    pub scope: Scope,
    pub question: String,
    /// Job position the question targets (free text, e.g. "Backend").
    pub position_tag: Option<String>,
    pub active: bool,
    /// 1-based, dense within the owner's list.
    pub position: i32,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateInterviewQuestion {
    pub question: String,
    pub position_tag: Option<String>,
    /// Default `true`.
    pub active: Option<bool>,
}

/// Omitted fields stay unchanged; an empty `position_tag` clears it.
#[derive(Deserialize, ToSchema)]
pub struct UpdateInterviewQuestion {
    pub question: Option<String>,
    pub position_tag: Option<String>,
    pub active: Option<bool>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct QuestionListQuery {
    /// Org admins: `organization` (default, own list) or `global` (read-only global list).
    /// Platform admins always get the global list.
    pub scope: Option<Scope>,
}

/// Validated question values (shared with the importer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionDraft {
    pub question: String,
    pub position_tag: Option<String>,
    pub active: bool,
}

impl QuestionDraft {
    pub fn validate(
        question: &str,
        position_tag: Option<&str>,
        active: bool,
        errors: &mut Errors,
    ) -> Option<Self> {
        let question = errors.check(validate::text("question", question, 1000));
        let position_tag = errors.check(validate::optional_text("position_tag", position_tag, 50));
        Some(Self {
            question: question?,
            position_tag: position_tag?,
            active,
        })
    }
}

/// The question list of one owner (`None` = global).
pub(super) fn question_list(owner: Owner) -> List {
    List {
        table: "interview_questions",
        filter: "organization_id IS NOT DISTINCT FROM $1",
        key: owner,
    }
}

fn select_sql() -> String {
    format!(
        "SELECT id, {SCOPE_SQL} AS scope, question, position_tag, active, position FROM interview_questions"
    )
}

async fn questions(tx: &mut Tx, owner: Owner) -> Result<Vec<InterviewQuestion>, ApiError> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE organization_id IS NOT DISTINCT FROM $1 ORDER BY position",
        select_sql()
    )))
    .bind(owner)
    .fetch_all(&mut **tx)
    .await?)
}

async fn fetch_writable(tx: &mut Tx, owner: Owner, id: Uuid) -> Result<InterviewQuestion, ApiError> {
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

/// Appends validated questions to the owner's list (list lock held); returns their ids.
pub(super) async fn append(
    tx: &mut Tx,
    owner: Owner,
    drafts: &[QuestionDraft],
) -> Result<Vec<Uuid>, ApiError> {
    let mut position = question_list(owner).next_position(tx).await?;
    let mut ids = Vec::with_capacity(drafts.len());
    for d in drafts {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO interview_questions (id, organization_id, question, position_tag, active, position)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(owner)
        .bind(&d.question)
        .bind(&d.position_tag)
        .bind(d.active)
        .bind(position)
        .execute(&mut **tx)
        .await?;
        ids.push(id);
        position += 1;
    }
    Ok(ids)
}

/// One owner's questions ordered by position (org admin: own list by default, `scope=global`
/// for the read-only global list; platform admin: global).
#[utoipa::path(
    operation_id = "list_interview_questions",
    get, path = "/v1/interview-questions", tag = "materials", security(("bearer" = [])),
    params(QuestionListQuery),
    responses((status = 200, body = Vec<InterviewQuestion>), (status = 403, body = crate::error::Problem))
)]
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<QuestionListQuery>,
) -> Result<Json<Vec<InterviewQuestion>>, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let owner = match q.scope {
        Some(Scope::Global) => None,
        _ => ctx.owner,
    };
    let rows = questions(&mut ctx.tx, owner).await?;
    ctx.commit().await?;
    Ok(Json(rows))
}

/// Append a question to the caller's list.
#[utoipa::path(
    operation_id = "create_interview_question",
    post, path = "/v1/interview-questions", tag = "materials", security(("bearer" = [])),
    request_body = CreateInterviewQuestion,
    responses((status = 201, body = InterviewQuestion), (status = 422, body = crate::error::Problem))
)]
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreateInterviewQuestion>,
) -> Result<(StatusCode, Json<InterviewQuestion>), ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let mut errors = Errors::default();
    let draft = QuestionDraft::validate(
        &req.question,
        req.position_tag.as_deref(),
        req.active.unwrap_or(true),
        &mut errors,
    );
    errors.finish()?;
    let draft = draft.ok_or_else(|| ApiError::Internal(anyhow::anyhow!("draft without errors")))?;
    question_list(ctx.owner).lock(&mut ctx.tx).await?;
    let id = append(&mut ctx.tx, ctx.owner, std::slice::from_ref(&draft)).await?[0];
    ctx.audit(
        "interview_question.created",
        "interview_question",
        Some(id),
        json!({}),
    )
    .await?;
    let question = fetch_writable(&mut ctx.tx, ctx.owner, id).await?;
    ctx.commit().await?;
    Ok((StatusCode::CREATED, Json(question)))
}

/// Update a question the caller owns (`active` toggles it).
#[utoipa::path(
    operation_id = "update_interview_question",
    patch, path = "/v1/interview-questions/{id}", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    request_body = UpdateInterviewQuestion,
    responses(
        (status = 200, body = InterviewQuestion),
        (status = 404, body = crate::error::Problem),
        (status = 422, body = crate::error::Problem),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateInterviewQuestion>,
) -> Result<Json<InterviewQuestion>, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let cur = fetch_writable(&mut ctx.tx, ctx.owner, id).await?;
    let mut errors = Errors::default();
    let draft = QuestionDraft::validate(
        req.question.as_deref().unwrap_or(&cur.question),
        req.position_tag.as_deref().or(cur.position_tag.as_deref()),
        req.active.unwrap_or(cur.active),
        &mut errors,
    );
    errors.finish()?;
    let d = draft.ok_or_else(|| ApiError::Internal(anyhow::anyhow!("draft without errors")))?;
    sqlx::query(
        "UPDATE interview_questions SET question = $2, position_tag = $3, active = $4, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(&d.question)
    .bind(&d.position_tag)
    .bind(d.active)
    .execute(&mut *ctx.tx)
    .await?;
    ctx.audit(
        "interview_question.updated",
        "interview_question",
        Some(id),
        json!({ "active": d.active }),
    )
    .await?;
    let question = fetch_writable(&mut ctx.tx, ctx.owner, id).await?;
    ctx.commit().await?;
    Ok(Json(question))
}

/// Delete a question the caller owns; later questions move up so positions stay 1..n.
#[utoipa::path(
    operation_id = "delete_interview_question",
    delete, path = "/v1/interview-questions/{id}", tag = "materials", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = crate::error::Problem))
)]
pub async fn remove(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let list = question_list(ctx.owner);
    list.lock(&mut ctx.tx).await?;
    let cur = fetch_writable(&mut ctx.tx, ctx.owner, id).await?;
    sqlx::query("DELETE FROM interview_questions WHERE id = $1")
        .bind(id)
        .execute(&mut *ctx.tx)
        .await?;
    list.compact(&mut ctx.tx, cur.position).await?;
    ctx.audit(
        "interview_question.deleted",
        "interview_question",
        Some(id),
        json!({ "position": cur.position }),
    )
    .await?;
    ctx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Reorder the caller's whole list. `ids` must list every current question exactly once
/// (else 409).
#[utoipa::path(
    operation_id = "reorder_interview_questions",
    put, path = "/v1/interview-questions/order", tag = "materials", security(("bearer" = [])),
    request_body = ReorderRequest,
    responses(
        (status = 200, body = Vec<InterviewQuestion>),
        (status = 409, body = crate::error::Problem),
    )
)]
pub async fn reorder(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<ReorderRequest>,
) -> Result<Json<Vec<InterviewQuestion>>, ApiError> {
    let mut ctx = begin(&state, &auth).await?;
    let list = question_list(ctx.owner);
    list.lock(&mut ctx.tx).await?;
    list.reorder(&mut ctx.tx, &req.ids).await?;
    ctx.audit(
        "interview_questions.reordered",
        "interview_question",
        None,
        json!({ "count": req.ids.len() }),
    )
    .await?;
    let rows = questions(&mut ctx.tx, ctx.owner).await?;
    ctx.commit().await?;
    Ok(Json(rows))
}
