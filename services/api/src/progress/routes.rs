//! `/v1/me/progress|history` (the caller) and `/v1/talents/{id}/…` (org admins, own
//! organization's talents only; anything else is 404).

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::get,
};
use uuid::Uuid;

use super::{
    history::{self, HistoryItem, HistoryQuery},
    stats::{self, ProgressStats},
};
use crate::{
    assessment::sessions::{self as exam_sessions, ExamSession},
    auth::extract::AuthUser,
    conversation::sessions::{self as conversation_sessions, ConversationSession},
    db::{self, Tx},
    error::ApiError,
    pagination::Page,
    practice::attempts::practising_org,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/me/progress", get(my_progress))
        .route("/me/history", get(my_history))
        .route("/talents/{id}/progress", get(talent_progress))
        .route("/talents/{id}/history", get(talent_history))
        .route(
            "/talents/{id}/exam-sessions/{session_id}",
            get(talent_exam_session),
        )
        .route(
            "/talents/{id}/conversations/{session_id}",
            get(talent_conversation),
        )
        .route("/analytics/overview", get(super::analytics::overview))
}

/// The caller's own statistics in the current organization.
#[utoipa::path(
    operation_id = "get_my_progress",
    get, path = "/v1/me/progress", tag = "progress", security(("bearer" = [])),
    responses((status = 200, body = ProgressStats), (status = 403, body = crate::error::Problem))
)]
pub async fn my_progress(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ProgressStats>, ApiError> {
    let org = practising_org(&auth)?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    let stats = stats::load(&mut tx, org, auth.user_id).await?;
    tx.commit().await?;
    Ok(Json(stats))
}

/// The caller's practice attempts, exams, pre-tests, conversations and interviews, newest first.
#[utoipa::path(
    operation_id = "list_my_history",
    get, path = "/v1/me/history", tag = "progress", security(("bearer" = [])),
    params(HistoryQuery),
    responses((status = 200, body = Page<HistoryItem>), (status = 403, body = crate::error::Problem))
)]
pub async fn my_history(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<HistoryQuery>,
) -> Result<Json<Page<HistoryItem>>, ApiError> {
    let org = practising_org(&auth)?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    let page = history::page(&mut tx, org, auth.user_id, &q).await?;
    tx.commit().await?;
    Ok(Json(page))
}

/// Org admin context for one talent of the admin's organization (404 for anyone else).
async fn talent_tx(state: &AppState, auth: &AuthUser, talent: Uuid) -> Result<(Tx, Uuid), ApiError> {
    let org = auth.require_org_admin()?;
    let mut tx = db::scoped(&state.db, auth).await?;
    let member: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM org_memberships
                        WHERE organization_id = $1 AND user_id = $2 AND role = 'talent')",
    )
    .bind(org)
    .bind(talent)
    .fetch_one(&mut *tx)
    .await?;
    if !member {
        return Err(ApiError::NotFound);
    }
    Ok((tx, org))
}

/// Statistics of one talent (org admins).
#[utoipa::path(
    operation_id = "get_talent_progress",
    get, path = "/v1/talents/{id}/progress", tag = "progress", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, body = ProgressStats),
        (status = 403, body = crate::error::Problem),
        (status = 404, body = crate::error::Problem)
    )
)]
pub async fn talent_progress(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<ProgressStats>, ApiError> {
    let (mut tx, org) = talent_tx(&state, &auth, id).await?;
    let stats = stats::load(&mut tx, org, id).await?;
    tx.commit().await?;
    Ok(Json(stats))
}

/// History of one talent (org admins).
#[utoipa::path(
    operation_id = "list_talent_history",
    get, path = "/v1/talents/{id}/history", tag = "progress", security(("bearer" = [])),
    params(("id" = Uuid, Path), HistoryQuery),
    responses(
        (status = 200, body = Page<HistoryItem>),
        (status = 403, body = crate::error::Problem),
        (status = 404, body = crate::error::Problem)
    )
)]
pub async fn talent_history(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(q): Query<HistoryQuery>,
) -> Result<Json<Page<HistoryItem>>, ApiError> {
    let (mut tx, org) = talent_tx(&state, &auth, id).await?;
    let page = history::page(&mut tx, org, id, &q).await?;
    tx.commit().await?;
    Ok(Json(page))
}

/// One exam or pre-test of a talent with answers and result (org admins).
#[utoipa::path(
    operation_id = "get_talent_exam_session",
    get, path = "/v1/talents/{id}/exam-sessions/{session_id}", tag = "progress", security(("bearer" = [])),
    params(("id" = Uuid, Path), ("session_id" = Uuid, Path)),
    responses(
        (status = 200, body = ExamSession),
        (status = 403, body = crate::error::Problem),
        (status = 404, body = crate::error::Problem)
    )
)]
pub async fn talent_exam_session(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((id, session_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<ExamSession>, ApiError> {
    let (mut tx, _) = talent_tx(&state, &auth, id).await?;
    let session = exam_sessions::load(&mut tx, session_id, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(Json(session))
}

/// One conversation or interview of a talent with transcript and report (org admins).
#[utoipa::path(
    operation_id = "get_talent_conversation",
    get, path = "/v1/talents/{id}/conversations/{session_id}", tag = "progress", security(("bearer" = [])),
    params(("id" = Uuid, Path), ("session_id" = Uuid, Path)),
    responses(
        (status = 200, body = ConversationSession),
        (status = 403, body = crate::error::Problem),
        (status = 404, body = crate::error::Problem)
    )
)]
pub async fn talent_conversation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((id, session_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<ConversationSession>, ApiError> {
    let (mut tx, _) = talent_tx(&state, &auth, id).await?;
    let session = conversation_sessions::load(&mut tx, session_id, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(Json(session))
}
