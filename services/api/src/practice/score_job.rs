//! Job handler `pronunciation.score`: load the attempt and its audio, call the scorer, store the
//! result, then finalizes the exam session the attempt answers (if any). Runs as the attempt's
//! owner (RLS-scoped to the job's organization and user).

use anyhow::{Context, anyhow};
use serde::Deserialize;
use sqlx::types::Json as SqlJson;
use uuid::Uuid;

use super::{attempts::AttemptStatus, audio_store};
use crate::{
    assessment, db,
    jobs::{self, ClaimedJob, Decision},
    realtime::{self, Event},
    scoring::ScoreInput,
    state::AppState,
};

pub const KIND: &str = super::attempts::SCORE_JOB;

#[derive(Deserialize)]
struct Payload {
    attempt_id: Uuid,
    user_id: Uuid,
}

pub async fn process(state: &AppState, job: &ClaimedJob) -> anyhow::Result<()> {
    let org = job
        .organization_id
        .ok_or_else(|| anyhow!("score job without organization"))?;
    let payload: Payload =
        serde_json::from_value(job.payload.clone()).context("invalid score job payload")?;

    // 1. Load and mark processing (skip finished attempts: processing is at-least-once).
    let mut tx = db::as_user(&state.db, payload.user_id, Some(org)).await?;
    let row: Option<(AttemptStatus, String, String)> = sqlx::query_as(
        "SELECT status, target_text, target_ipa FROM pronunciation_attempts
         WHERE id = $1 AND user_id = $2 FOR UPDATE",
    )
    .bind(payload.attempt_id)
    .bind(payload.user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let audio = audio_store::get(&mut tx, state.store.as_ref(), payload.attempt_id, payload.user_id).await?;
    let (Some((status, target_text, target_ipa)), Some(audio)) = (row, audio) else {
        jobs::fail(&mut tx, job.id, "attempt or audio no longer exists").await?;
        tx.commit().await?;
        return Ok(());
    };
    if matches!(status, AttemptStatus::Done | AttemptStatus::Failed) {
        jobs::complete(&mut tx, job.id).await?;
        tx.commit().await?;
        return Ok(());
    }
    sqlx::query("UPDATE pronunciation_attempts SET status = 'processing', updated_at = now() WHERE id = $1")
        .bind(payload.attempt_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    // 2. Score outside any transaction.
    let outcome = state
        .scorer
        .score(ScoreInput {
            audio: audio.data,
            mime_type: audio.mime_type,
            target_text,
            target_ipa,
        })
        .await;

    // 3. Store the result or the retry decision; announce final states after the commit.
    let mut tx = db::as_user(&state.db, payload.user_id, Some(org)).await?;
    let mut events = Vec::new();
    match outcome {
        Ok(result) => {
            sqlx::query(
                "UPDATE pronunciation_attempts
                 SET status = 'done', score = $2, spoken_ipa = $3, phonemes = $4, model_version = $5,
                     error_code = NULL, scored_at = now(), updated_at = now()
                 WHERE id = $1",
            )
            .bind(payload.attempt_id)
            .bind(result.score)
            .bind(&result.spoken_ipa)
            .bind(SqlJson(&result.phonemes))
            .bind(&result.model_version)
            .execute(&mut *tx)
            .await?;
            events.push(Event::AttemptUpdated {
                attempt_id: payload.attempt_id,
                status: AttemptStatus::Done,
                score: Some(result.score),
            });
            for session_id in assessment::finalize_for_attempt(&mut tx, payload.attempt_id).await? {
                events.push(Event::ExamSessionCompleted { session_id });
            }
            jobs::complete(&mut tx, job.id).await?;
        }
        Err(err) => {
            let message = err.to_string();
            match jobs::decide(&err, job.attempts, job.max_attempts, job.age()) {
                Decision::Retry { delay, refund } => {
                    tracing::warn!(job = %job.id, error = %message, ?delay, "scoring retry scheduled");
                    sqlx::query(
                        "UPDATE pronunciation_attempts SET status = 'queued', updated_at = now() WHERE id = $1",
                    )
                    .bind(payload.attempt_id)
                    .execute(&mut *tx)
                    .await?;
                    jobs::retry(&mut tx, job.id, delay, refund, &message).await?;
                }
                Decision::Fail(code) => {
                    tracing::warn!(job = %job.id, error = %message, code = code.as_str(), "scoring failed");
                    sqlx::query(
                        "UPDATE pronunciation_attempts SET status = 'failed', error_code = $2, updated_at = now()
                         WHERE id = $1",
                    )
                    .bind(payload.attempt_id)
                    .bind(code)
                    .execute(&mut *tx)
                    .await?;
                    events.push(Event::AttemptUpdated {
                        attempt_id: payload.attempt_id,
                        status: AttemptStatus::Failed,
                        score: None,
                    });
                    for session_id in assessment::finalize_for_attempt(&mut tx, payload.attempt_id).await? {
                        events.push(Event::ExamSessionCompleted { session_id });
                    }
                    jobs::fail(&mut tx, job.id, &message).await?;
                }
            }
        }
    }
    tx.commit().await?;
    for event in &events {
        realtime::publish(state, payload.user_id, event).await;
    }
    Ok(())
}
