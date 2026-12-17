//! Exams and the placement pre-test (M4).
//!
//! An exam session snapshots an exam set (title, category, ordered sentences) when it starts.
//! Each answer is a pronunciation attempt (`origin = 'exam'`) scored by the M3 job runner.
//! Finishing moves the session to `scoring`; whichever comes last — the finish call or the score
//! job of the last pending answer — finalizes it ([`finalize_if_ready`], session row locked).
//! A placement session (`purpose = 'placement'`) also records the talent's starting level.
//!
//! Sessions belong to one user in one organization; RLS admits only that user and every query
//! also filters `user_id`. Another user's session is a 404.

pub mod default_set;
pub mod placement;
pub mod result;
pub mod sessions;

use axum::Router;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use self::result::{AnswerOutcome, compute, level_for};
use crate::{db::Tx, materials::TopicLevel, practice::attempts::AttemptStatus, state::AppState};

pub fn router() -> Router<AppState> {
    sessions::router().merge(placement::router())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum ExamPurpose {
    Exam,
    Placement,
}

impl ExamPurpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exam => "exam",
            Self::Placement => "placement",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum SessionStatus {
    /// Answers can be recorded.
    InProgress,
    /// Finished by the talent; waiting for answers to be scored.
    Scoring,
    /// Score (and level for a placement) available.
    Completed,
}

pub(crate) fn outcome(status: Option<AttemptStatus>) -> AnswerOutcome {
    match status {
        None => AnswerOutcome::Unanswered,
        Some(AttemptStatus::Queued | AttemptStatus::Processing) => AnswerOutcome::Pending,
        Some(AttemptStatus::Done) => AnswerOutcome::Scored,
        Some(AttemptStatus::Failed) => AnswerOutcome::Failed,
    }
}

/// Completes a `scoring` session once no answer is pending. Locks the session row, so of two
/// concurrent callers exactly one finalizes; a no-op for any other status (idempotent).
pub async fn finalize_if_ready(tx: &mut Tx, session_id: Uuid) -> Result<bool, sqlx::Error> {
    let row: Option<(SessionStatus, ExamPurpose, Uuid, Uuid)> = sqlx::query_as(
        "SELECT status, purpose, organization_id, user_id FROM exam_sessions WHERE id = $1 FOR UPDATE",
    )
    .bind(session_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((SessionStatus::Scoring, purpose, org, user)) = row else {
        return Ok(false);
    };
    let answers: Vec<(Option<AttemptStatus>, Option<f32>)> = sqlx::query_as(
        "SELECT t.status, t.score FROM exam_answers a
         LEFT JOIN pronunciation_attempts t ON t.id = a.attempt_id
         WHERE a.session_id = $1",
    )
    .bind(session_id)
    .fetch_all(&mut **tx)
    .await?;
    let outcomes: Vec<(AnswerOutcome, Option<f32>)> = answers
        .into_iter()
        .map(|(s, score)| (outcome(s), score))
        .collect();
    let computed = compute(&outcomes);
    if computed.pending > 0 {
        return Ok(false);
    }
    let level: Option<TopicLevel> = match purpose {
        ExamPurpose::Placement => computed.score.map(level_for),
        ExamPurpose::Exam => None,
    };
    sqlx::query(
        "UPDATE exam_sessions SET status = 'completed', score = $2, level = $3, completed_at = now(),
                updated_at = now()
         WHERE id = $1",
    )
    .bind(session_id)
    .bind(computed.score)
    .bind(level)
    .execute(&mut **tx)
    .await?;
    if let (ExamPurpose::Placement, Some(score), Some(level)) = (purpose, computed.score, level) {
        sqlx::query(
            "INSERT INTO placement_tests (organization_id, user_id, session_id, status, score, level)
             VALUES ($1, $2, $3, 'completed', $4, $5)",
        )
        .bind(org)
        .bind(user)
        .bind(session_id)
        .bind(score)
        .bind(level)
        .execute(&mut **tx)
        .await?;
    }
    Ok(true)
}

/// Called by the score job after an attempt reached `done`/`failed`: finalizes the exam session
/// the attempt answers, if any (runs in the job's RLS context for the attempt's owner). Returns the
/// sessions it completed.
pub async fn finalize_for_attempt(tx: &mut Tx, attempt_id: Uuid) -> Result<Vec<Uuid>, sqlx::Error> {
    let sessions: Vec<Uuid> = sqlx::query_scalar("SELECT session_id FROM exam_answers WHERE attempt_id = $1")
        .bind(attempt_id)
        .fetch_all(&mut **tx)
        .await?;
    let mut completed = Vec::new();
    for session in sessions {
        if finalize_if_ready(tx, session).await? {
            completed.push(session);
        }
    }
    Ok(completed)
}
