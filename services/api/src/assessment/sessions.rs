//! `/v1/exam-sessions*` — start or resume an exam, record answers, finish, read results and
//! history.

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{
    ExamPurpose, SessionStatus, finalize_if_ready, outcome,
    result::{self, AnswerOutcome, WeakPhoneme},
};
use crate::{
    audio::MAX_AUDIO_BYTES,
    auth::{extract::AuthUser, rate_limit},
    db::{self, Tx},
    error::ApiError,
    materials::{PronunciationKind, TopicLevel},
    pagination::{Page, clamp_limit},
    practice::attempts::{self, Attempt, Origin, SUBMIT_LIMIT, Target, practising_org},
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/exam-sessions", get(list).post(start))
        .route("/exam-sessions/{id}", get(detail))
        .route(
            "/exam-sessions/{id}/answers/{position}",
            post(answer).layer(DefaultBodyLimit::max(MAX_AUDIO_BYTES + 64 * 1024)),
        )
        .route("/exam-sessions/{id}/finish", post(finish))
}

/// One exam or placement session without its answers (history rows).
#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ExamSessionSummary {
    pub id: Uuid,
    /// `null` when the set was deleted later (the snapshot stays).
    pub exam_set_id: Option<Uuid>,
    pub purpose: ExamPurpose,
    pub title: String,
    pub category: String,
    pub status: SessionStatus,
    pub item_count: i32,
    /// Positions with a recording.
    pub answered_count: i64,
    /// 0–100, one decimal; set once `completed` (`null` if nothing could be scored).
    pub score: Option<f32>,
    /// Placement sessions only.
    pub level: Option<TopicLevel>,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// One sentence of the session with its newest recording.
#[derive(Debug, Serialize, ToSchema)]
pub struct ExamAnswer {
    /// 1-based.
    pub position: i32,
    pub sentence: String,
    pub ipa: String,
    pub outcome: AnswerOutcome,
    pub attempt: Option<Attempt>,
}

/// Analysis of a completed session.
#[derive(Debug, Serialize, ToSchema)]
pub struct ExamResult {
    pub score: Option<f32>,
    pub level: Option<TopicLevel>,
    pub scored: i32,
    /// Not recorded; counted as 0.
    pub skipped: i32,
    /// Scoring failed; left out of the score.
    pub failed: i32,
    /// Worst first, at most 10.
    pub weak_phonemes: Vec<WeakPhoneme>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExamSession {
    #[serde(flatten)]
    pub summary: ExamSessionSummary,
    /// Ordered by `position`.
    pub answers: Vec<ExamAnswer>,
    /// Only when `status` is `completed`.
    pub result: Option<ExamResult>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct StartExam {
    pub exam_set_id: Uuid,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SessionQuery {
    pub purpose: Option<ExamPurpose>,
    /// Id of the last session of the previous page.
    pub cursor: Option<Uuid>,
    /// 1–100, default 20.
    pub limit: Option<i64>,
}

const SUMMARY_SQL: &str =
    "SELECT s.id, s.exam_set_id, s.purpose, s.title, s.category, s.status, s.item_count,
        (SELECT count(*) FROM exam_answers a WHERE a.session_id = s.id AND a.attempt_id IS NOT NULL)
          AS answered_count,
        s.score, s.level, s.started_at, s.finished_at, s.completed_at
   FROM exam_sessions s";

/// Starts a session on a visible, active set with items, or returns the caller's running one.
/// `Ok((created, id))`; a missing/inactive/empty/foreign set is 404.
pub(crate) async fn start_session(
    tx: &mut Tx,
    auth: &AuthUser,
    org: Uuid,
    set_id: Uuid,
    purpose: ExamPurpose,
) -> Result<(bool, Uuid), ApiError> {
    let (title, category): (String, String) = sqlx::query_as(
        "SELECT title, category FROM exam_sets
         WHERE id = $1 AND (organization_id IS NULL OR organization_id = $2) AND active",
    )
    .bind(set_id)
    .bind(org)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    let items: Vec<(Uuid, String, String)> =
        sqlx::query_as("SELECT id, sentence, ipa FROM exam_items WHERE exam_set_id = $1 ORDER BY position")
            .bind(set_id)
            .fetch_all(&mut **tx)
            .await?;
    if items.is_empty() {
        return Err(ApiError::NotFound);
    }
    let created: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO exam_sessions (organization_id, user_id, exam_set_id, purpose, title, category, item_count)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (user_id, purpose, exam_set_id) WHERE status = 'in_progress' DO NOTHING
         RETURNING id",
    )
    .bind(org)
    .bind(auth.user_id)
    .bind(set_id)
    .bind(purpose)
    .bind(&title)
    .bind(&category)
    .bind(i32::try_from(items.len()).unwrap_or(i32::MAX))
    .fetch_optional(&mut **tx)
    .await?;
    let Some(id) = created else {
        let id: Uuid = sqlx::query_scalar(
            "SELECT id FROM exam_sessions
             WHERE user_id = $1 AND purpose = $2 AND exam_set_id = $3 AND status = 'in_progress'",
        )
        .bind(auth.user_id)
        .bind(purpose)
        .bind(set_id)
        .fetch_one(&mut **tx)
        .await?;
        return Ok((false, id));
    };
    let (ids, sentences, ipas): (Vec<Uuid>, Vec<String>, Vec<String>) = items.into_iter().fold(
        (Vec::new(), Vec::new(), Vec::new()),
        |(mut a, mut b, mut c), (id, s, i)| {
            a.push(id);
            b.push(s);
            c.push(i);
            (a, b, c)
        },
    );
    sqlx::query(
        "INSERT INTO exam_answers (session_id, organization_id, user_id, position, exam_item_id, sentence, ipa)
         SELECT $1, $2, $3, t.ord::int, t.item_id, t.sentence, t.ipa
         FROM unnest($4::uuid[], $5::text[], $6::text[]) WITH ORDINALITY AS t(item_id, sentence, ipa, ord)",
    )
    .bind(id)
    .bind(org)
    .bind(auth.user_id)
    .bind(&ids)
    .bind(&sentences)
    .bind(&ipas)
    .execute(&mut **tx)
    .await?;
    Ok((true, id))
}

/// The caller's own session with answers (and the result once completed).
pub(crate) async fn load(tx: &mut Tx, id: Uuid, user: Uuid) -> Result<Option<ExamSession>, sqlx::Error> {
    let summary: Option<ExamSessionSummary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SUMMARY_SQL} WHERE s.id = $1 AND s.user_id = $2"
    )))
    .bind(id)
    .bind(user)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(summary) = summary else { return Ok(None) };
    let rows: Vec<(i32, String, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT position, sentence, ipa, attempt_id FROM exam_answers
         WHERE session_id = $1 AND user_id = $2 ORDER BY position",
    )
    .bind(id)
    .bind(user)
    .fetch_all(&mut **tx)
    .await?;
    let ids: Vec<Uuid> = rows.iter().filter_map(|r| r.3).collect();
    let mut found = attempts::find_many(tx, &ids, user).await?;
    let answers: Vec<ExamAnswer> = rows
        .into_iter()
        .map(|(position, sentence, ipa, attempt_id)| {
            let attempt = attempt_id
                .and_then(|aid| found.iter().position(|a| a.id == aid))
                .map(|i| found.swap_remove(i));
            ExamAnswer {
                position,
                sentence,
                ipa,
                outcome: outcome(attempt.as_ref().map(|a| a.status)),
                attempt,
            }
        })
        .collect();
    let result = (summary.status == SessionStatus::Completed).then(|| {
        let outcomes: Vec<(AnswerOutcome, Option<f32>)> = answers
            .iter()
            .map(|a| (a.outcome, a.attempt.as_ref().and_then(|t| t.score)))
            .collect();
        let computed = result::compute(&outcomes);
        let phonemes = answers
            .iter()
            .filter(|a| a.outcome == AnswerOutcome::Scored)
            .filter_map(|a| a.attempt.as_ref()?.phonemes.as_ref())
            .flatten();
        ExamResult {
            score: summary.score,
            level: summary.level,
            scored: computed.scored,
            skipped: computed.skipped,
            failed: computed.failed,
            weak_phonemes: result::weak_phonemes(phonemes),
        }
    });
    Ok(Some(ExamSession {
        summary,
        answers,
        result,
    }))
}

/// Starts an exam on an active set (snapshotting its sentences), or resumes the running one.
#[utoipa::path(
    operation_id = "start_exam_session",
    post, path = "/v1/exam-sessions", tag = "exams", security(("bearer" = [])),
    request_body = StartExam,
    responses(
        (status = 201, body = ExamSession, description = "Sesi baru"),
        (status = 200, body = ExamSession, description = "Sesi yang sedang berjalan dilanjutkan"),
        (status = 403, body = crate::error::Problem),
        (status = 404, body = crate::error::Problem, description = "Set tidak ada, nonaktif, atau kosong"),
    )
)]
pub async fn start(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<StartExam>,
) -> Result<(StatusCode, Json<ExamSession>), ApiError> {
    let org = practising_org(&auth)?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    let (created, id) = start_session(&mut tx, &auth, org, req.exam_set_id, ExamPurpose::Exam).await?;
    let session = load(&mut tx, id, auth.user_id).await?.ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(session)))
}

/// The caller's own sessions (exams and placements), newest first.
#[utoipa::path(
    operation_id = "list_exam_sessions",
    get, path = "/v1/exam-sessions", tag = "exams", security(("bearer" = [])),
    params(SessionQuery),
    responses((status = 200, body = Page<ExamSessionSummary>), (status = 403, body = crate::error::Problem))
)]
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<SessionQuery>,
) -> Result<Json<Page<ExamSessionSummary>>, ApiError> {
    practising_org(&auth)?;
    let limit = clamp_limit(q.limit);
    let mut tx = db::scoped(&state.db, &auth).await?;
    let rows: Vec<ExamSessionSummary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SUMMARY_SQL}
         WHERE s.user_id = $1
           AND ($2::text IS NULL OR s.purpose = $2)
           AND ($3::uuid IS NULL OR s.id < $3)
         ORDER BY s.id DESC LIMIT $4"
    )))
    .bind(auth.user_id)
    .bind(q.purpose)
    .bind(q.cursor)
    .bind(limit + 1)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(Page::from_rows(rows, limit, |s| s.id)))
}

/// One own session with its answers; `result` once completed (poll while `scoring`).
#[utoipa::path(
    operation_id = "get_exam_session",
    get, path = "/v1/exam-sessions/{id}", tag = "exams", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 200, body = ExamSession), (status = 404, body = crate::error::Problem))
)]
pub async fn detail(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<ExamSession>, ApiError> {
    practising_org(&auth)?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    let session = load(&mut tx, id, auth.user_id).await?.ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(Json(session))
}

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct AnswerForm {
    /// WAV, PCM 16-bit mono, 8–48 kHz, 0.3–15 s, at most 1.5 MB.
    #[schema(value_type = String, format = Binary)]
    audio: Vec<u8>,
}

/// Records (or re-records) the answer for one position; scoring runs in the background.
#[utoipa::path(
    operation_id = "answer_exam_item",
    post, path = "/v1/exam-sessions/{id}/answers/{position}", tag = "exams", security(("bearer" = [])),
    params(("id" = Uuid, Path), ("position" = i32, Path, description = "1-based")),
    request_body(content_type = "multipart/form-data", content = AnswerForm),
    responses(
        (status = 202, body = Attempt),
        (status = 404, body = crate::error::Problem),
        (status = 409, body = crate::error::Problem, description = "Sesi sudah selesai"),
        (status = 413, body = crate::error::Problem),
        (status = 422, body = crate::error::Problem),
        (status = 429, body = crate::error::Problem),
    )
)]
pub async fn answer(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((id, position)): Path<(Uuid, i32)>,
    multipart: Multipart,
) -> Result<(StatusCode, Json<Attempt>), ApiError> {
    let org = practising_org(&auth)?;
    rate_limit::hit(
        &state,
        "pronunciation",
        &auth.user_id.to_string(),
        SUBMIT_LIMIT,
        60,
    )
    .await?;
    let (_, audio) = attempts::read_form(multipart).await?;
    let mut errors = Vec::new();
    let Some((info, audio)) = attempts::validate_audio(audio, &mut errors) else {
        return Err(ApiError::Validation(errors));
    };

    let mut tx = db::scoped(&state.db, &auth).await?;
    let status: SessionStatus =
        sqlx::query_scalar("SELECT status FROM exam_sessions WHERE id = $1 AND user_id = $2 FOR UPDATE")
            .bind(id)
            .bind(auth.user_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ApiError::NotFound)?;
    let (answer_id, sentence, ipa): (Uuid, String, String) = sqlx::query_as(
        "SELECT id, sentence, ipa FROM exam_answers WHERE session_id = $1 AND position = $2 AND user_id = $3",
    )
    .bind(id)
    .bind(position)
    .bind(auth.user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    if status != SessionStatus::InProgress {
        return Err(ApiError::Conflict("Sesi ujian sudah selesai".into()));
    }
    let (attempt, upload) = attempts::enqueue(
        &mut tx,
        org,
        auth.user_id,
        &Target {
            item_id: None,
            kind: PronunciationKind::Sentence,
            text: &sentence,
            ipa: &ipa,
            origin: Origin::Exam,
        },
        &info,
        &audio,
        &state.store,
    )
    .await?;
    sqlx::query("UPDATE exam_answers SET attempt_id = $2, answered_at = now() WHERE id = $1")
        .bind(answer_id)
        .bind(attempt.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE exam_sessions SET updated_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    upload.keep();
    state.jobs_wake.notify_one();
    Ok((StatusCode::ACCEPTED, Json(attempt)))
}

/// Ends the session: unanswered sentences count 0; completes as soon as every recording is
/// scored (`scoring` until then). Idempotent.
#[utoipa::path(
    operation_id = "finish_exam_session",
    post, path = "/v1/exam-sessions/{id}/finish", tag = "exams", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 200, body = ExamSession), (status = 404, body = crate::error::Problem))
)]
pub async fn finish(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<ExamSession>, ApiError> {
    practising_org(&auth)?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    sqlx::query_scalar::<_, SessionStatus>(
        "SELECT status FROM exam_sessions WHERE id = $1 AND user_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(auth.user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    sqlx::query(
        "UPDATE exam_sessions SET status = 'scoring', finished_at = now(), updated_at = now()
         WHERE id = $1 AND status = 'in_progress'",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    finalize_if_ready(&mut tx, id).await?;
    let session = load(&mut tx, id, auth.user_id).await?.ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(Json(session))
}
