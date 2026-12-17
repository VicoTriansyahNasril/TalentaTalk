//! `/v1/placement*` — the onboarding pre-test that sets a talent's starting level.
//!
//! The pre-test is an exam session (`purpose = 'placement'`) on the placement set: an active
//! exam set with items whose category is `placement`, `pre-test` or `pretest` (any case), the
//! caller's organization's first, else the global one, newest first. Finalizing it writes a
//! `placement_tests` row; the newest completed row is the current level.

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    ExamPurpose,
    sessions::{ExamSession, load, start_session},
};
use crate::{
    auth::extract::AuthUser,
    db::{self, Tx},
    error::ApiError,
    materials::TopicLevel,
    practice::attempts::practising_org,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/placement", get(status))
        .route("/placement/start", post(start))
        .route("/placement/skip", post(skip))
}

/// Exam set categories that mark the placement pre-test (compared lower-cased and trimmed).
pub const PLACEMENT_CATEGORIES: &[&str] = &["placement", "pre-test", "pretest"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum PlacementState {
    /// Neither taken nor skipped (show onboarding).
    None,
    Completed,
    Skipped,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PlacementStatus {
    pub status: PlacementState,
    /// A placement set exists for the caller.
    pub available: bool,
    /// Current starting level (`beginner` after a skip).
    pub level: Option<TopicLevel>,
    pub score: Option<f32>,
    pub taken_at: Option<DateTime<Utc>>,
    /// Session of the current result (completed only).
    pub session_id: Option<Uuid>,
    /// Own placement session still running or being scored (resume or wait for it).
    pub pending_session_id: Option<Uuid>,
}

async fn placement_set(tx: &mut Tx, org: Uuid) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT s.id FROM exam_sets s
         WHERE (s.organization_id IS NULL OR s.organization_id = $1) AND s.active
           AND lower(btrim(s.category)) = ANY($2)
           AND EXISTS (SELECT 1 FROM exam_items i WHERE i.exam_set_id = s.id)
         ORDER BY (s.organization_id IS NULL), s.id DESC
         LIMIT 1",
    )
    .bind(org)
    .bind(PLACEMENT_CATEGORIES)
    .fetch_optional(&mut **tx)
    .await
}

/// (status, score, level, created_at, session_id) of a `placement_tests` row.
type PlacementRow = (String, Option<f32>, TopicLevel, DateTime<Utc>, Option<Uuid>);

async fn load_status(tx: &mut Tx, org: Uuid, user: Uuid) -> Result<PlacementStatus, sqlx::Error> {
    let available = placement_set(tx, org).await?.is_some();
    // Newest completed result wins; a skip only counts when nothing was completed.
    let current: Option<PlacementRow> = sqlx::query_as(
        "SELECT status, score, level, created_at, session_id FROM placement_tests
         WHERE user_id = $1
         ORDER BY (status = 'completed') DESC, id DESC
         LIMIT 1",
    )
    .bind(user)
    .fetch_optional(&mut **tx)
    .await?;
    let pending: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM exam_sessions
         WHERE user_id = $1 AND purpose = 'placement' AND status <> 'completed'
         ORDER BY id DESC LIMIT 1",
    )
    .bind(user)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(match current {
        None => PlacementStatus {
            status: PlacementState::None,
            available,
            level: None,
            score: None,
            taken_at: None,
            session_id: None,
            pending_session_id: pending,
        },
        Some((state, score, level, taken_at, session_id)) => PlacementStatus {
            status: if state == "completed" {
                PlacementState::Completed
            } else {
                PlacementState::Skipped
            },
            available,
            level: Some(level),
            score,
            taken_at: Some(taken_at),
            session_id,
            pending_session_id: pending,
        },
    })
}

/// The caller's placement state: none / completed (level) / skipped.
#[utoipa::path(
    operation_id = "get_placement_status",
    get, path = "/v1/placement", tag = "exams", security(("bearer" = [])),
    responses((status = 200, body = PlacementStatus), (status = 403, body = crate::error::Problem))
)]
pub async fn status(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<PlacementStatus>, ApiError> {
    let org = practising_org(&auth)?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    let status = load_status(&mut tx, org, auth.user_id).await?;
    tx.commit().await?;
    Ok(Json(status))
}

/// Starts the pre-test on the placement set (or resumes the running one). Retakes are allowed.
#[utoipa::path(
    operation_id = "start_placement",
    post, path = "/v1/placement/start", tag = "exams", security(("bearer" = [])),
    responses(
        (status = 201, body = ExamSession, description = "Sesi pre-test baru"),
        (status = 200, body = ExamSession, description = "Sesi pre-test yang berjalan dilanjutkan"),
        (status = 403, body = crate::error::Problem),
        (status = 404, body = crate::error::Problem, description = "Pre-test belum tersedia"),
    )
)]
pub async fn start(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<(StatusCode, Json<ExamSession>), ApiError> {
    let org = practising_org(&auth)?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    let set = placement_set(&mut tx, org)
        .await?
        .ok_or_else(|| ApiError::NotFoundDetail("Pre-test belum tersedia".into()))?;
    let (created, id) = start_session(&mut tx, &auth, org, set, ExamPurpose::Placement).await?;
    let session = load(&mut tx, id, auth.user_id).await?.ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok((
        if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(session),
    ))
}

/// Skips the pre-test for now (level `beginner`); 409 once a pre-test was completed.
#[utoipa::path(
    operation_id = "skip_placement",
    post, path = "/v1/placement/skip", tag = "exams", security(("bearer" = [])),
    responses(
        (status = 200, body = PlacementStatus),
        (status = 403, body = crate::error::Problem),
        (status = 409, body = crate::error::Problem, description = "Pre-test sudah diselesaikan"),
    )
)]
pub async fn skip(State(state): State<AppState>, auth: AuthUser) -> Result<Json<PlacementStatus>, ApiError> {
    let org = practising_org(&auth)?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    // Serialize concurrent skips of one user (no unique key covers "at most one skip").
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('placement-skip:' || $1::text, 0))")
        .bind(auth.user_id)
        .execute(&mut *tx)
        .await?;
    let current = load_status(&mut tx, org, auth.user_id).await?;
    match current.status {
        PlacementState::Completed => return Err(ApiError::Conflict("Pre-test sudah diselesaikan".into())),
        PlacementState::Skipped => {
            tx.commit().await?;
            return Ok(Json(current));
        }
        PlacementState::None => {}
    }
    sqlx::query(
        "INSERT INTO placement_tests (organization_id, user_id, status, level)
         VALUES ($1, $2, 'skipped', 'beginner')",
    )
    .bind(org)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;
    let status = load_status(&mut tx, org, auth.user_id).await?;
    tx.commit().await?;
    Ok(Json(status))
}
