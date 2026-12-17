//! Job handler `conversation.reply`: transcribe a spoken user turn, stream the assistant reply
//! (pushed as `conversation.delta` events), store it with the grammar feedback. Runs as the
//! session owner. Idempotent: a user turn that already has a reply or failed is skipped.

use anyhow::{Context, anyhow};
use futures::StreamExt;
use serde::Deserialize;
use sqlx::types::Json as SqlJson;
use uuid::Uuid;

use super::{
    ConversationKind,
    ai::{HistoryTurn, ReplyEvent, ReplyInput, Speaker, TranscribeInput, TurnFeedback},
    audio as turn_audio,
    turns::{self, ConversationTurn, TurnError, TurnInput, TurnRole, TurnStatus},
};
use crate::{
    db::{self, Tx},
    jobs::{self, ClaimedJob, Decision},
    practice::attempts::AttemptError,
    realtime::{self, Event},
    scoring::AiError,
    state::AppState,
};

pub const KIND: &str = super::REPLY_JOB;

/// (kind, context, level, interview questions) of the session.
type SessionRow = (ConversationKind, String, Option<String>, SqlJson<Vec<String>>);

#[derive(Deserialize)]
struct Payload {
    session_id: Uuid,
    turn_id: Uuid,
    user_id: Uuid,
}

/// Which AI call failed (decides the user-facing error code).
#[derive(Clone, Copy)]
enum Stage {
    Transcribe,
    Reply,
}

fn turn_error(code: AttemptError, stage: Stage) -> TurnError {
    match (code, stage) {
        (AttemptError::AiUnavailable, _) => TurnError::AiUnavailable,
        (AttemptError::AudioInvalid, Stage::Transcribe) => TurnError::AudioInvalid,
        _ => TurnError::ReplyFailed,
    }
}

struct ReplyCtx {
    org: Uuid,
    user: Uuid,
    session: Uuid,
    turn: Uuid,
}

pub async fn process(state: &AppState, job: &ClaimedJob) -> anyhow::Result<()> {
    let org = job
        .organization_id
        .ok_or_else(|| anyhow!("reply job without organization"))?;
    let p: Payload = serde_json::from_value(job.payload.clone()).context("invalid reply job payload")?;
    let c = ReplyCtx {
        org,
        user: p.user_id,
        session: p.session_id,
        turn: p.turn_id,
    };

    // 1. Load and mark processing.
    let mut tx = db::as_user(&state.db, c.user, Some(c.org)).await?;
    let row: Option<(TurnStatus, TurnInput, String, i32)> = sqlx::query_as(
        "SELECT status, input, text, seq FROM conversation_turns
         WHERE id = $1 AND user_id = $2 AND role = 'user' FOR UPDATE",
    )
    .bind(c.turn)
    .bind(c.user)
    .fetch_optional(&mut *tx)
    .await?;
    let session: Option<SessionRow> = sqlx::query_as(
        "SELECT kind, context, level, questions FROM conversation_sessions WHERE id = $1 AND user_id = $2",
    )
    .bind(c.session)
    .bind(c.user)
    .fetch_optional(&mut *tx)
    .await?;
    let (Some((status, input, mut text, seq)), Some((kind, context, level, questions))) = (row, session)
    else {
        jobs::fail(&mut tx, job.id, "turn or session no longer exists").await?;
        tx.commit().await?;
        return Ok(());
    };
    if matches!(status, TurnStatus::Done | TurnStatus::Failed) {
        jobs::complete(&mut tx, job.id).await?;
        tx.commit().await?;
        return Ok(());
    }
    set_status(&mut tx, c.turn, TurnStatus::Processing).await?;
    let audio = if input == TurnInput::Audio && text.is_empty() {
        turn_audio::get(&mut tx, state.store.as_ref(), c.turn, c.user).await?
    } else {
        None
    };
    tx.commit().await?;

    // 2. Transcribe a recording (once: a retried job finds the text already stored).
    let mut stt_version = None;
    if input == TurnInput::Audio && text.is_empty() {
        let Some(audio) = audio else {
            return fail(state, job, &c, TurnError::AudioInvalid, "audio missing").await;
        };
        let transcript = match state
            .conversation_ai
            .transcribe(TranscribeInput {
                audio: audio.data,
                mime_type: audio.mime_type,
            })
            .await
        {
            Ok(t) => t,
            Err(err) => return handle_error(state, job, &c, &err, Stage::Transcribe).await,
        };
        if transcript.text.is_empty() {
            return fail(state, job, &c, TurnError::NoSpeech, "no speech detected").await;
        }
        let mut tx = db::as_user(&state.db, c.user, Some(c.org)).await?;
        sqlx::query(
            "UPDATE conversation_turns SET text = $2, wpm = $3, speech_seconds = $4, model_version = $5,
                    updated_at = now()
             WHERE id = $1",
        )
        .bind(c.turn)
        .bind(&transcript.text)
        .bind(transcript.words_per_minute)
        .bind(transcript.speech_seconds)
        .bind(&transcript.model_version)
        .execute(&mut *tx)
        .await?;
        let turn = turns::find(&mut tx, c.turn, c.user).await?;
        tx.commit().await?;
        if let Some(turn) = turn {
            realtime::publish(
                state,
                c.user,
                &Event::ConversationTranscript {
                    session_id: c.session,
                    turn,
                },
            )
            .await;
        }
        stt_version = Some(transcript.model_version);
        text = transcript.text;
    }

    // 3. History before this turn and, for interviews, the next question.
    let mut tx = db::as_user(&state.db, c.user, Some(c.org)).await?;
    let earlier: Vec<(TurnRole, String, Option<String>)> = sqlx::query_as(
        "SELECT role, text, model_version FROM conversation_turns
         WHERE session_id = $1 AND seq < $2 AND status = 'done' AND text <> '' ORDER BY seq",
    )
    .bind(c.session)
    .bind(seq)
    .fetch_all(&mut *tx)
    .await?;
    if stt_version.is_none() && input == TurnInput::Audio {
        stt_version = sqlx::query_scalar("SELECT model_version FROM conversation_turns WHERE id = $1")
            .bind(c.turn)
            .fetch_one(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    let asked = earlier.iter().filter(|t| t.0 == TurnRole::Assistant).count();
    let next_question = match kind {
        ConversationKind::Interview => questions.0.get(asked).cloned(),
        ConversationKind::Conversation => None,
    };
    let history = earlier
        .into_iter()
        .map(|(role, text, _)| HistoryTurn {
            speaker: match role {
                TurnRole::User => Speaker::User,
                TurnRole::Assistant => Speaker::Assistant,
            },
            text,
        })
        .collect();

    // 4. Stream the reply, pushing every delta.
    let input = ReplyInput {
        kind,
        context,
        level,
        history,
        user_text: text,
        next_question,
    };
    let (reply, feedback) = match stream_reply(state, &c, input).await {
        Ok(done) => done,
        Err((err, partial)) => {
            if partial {
                realtime::publish(
                    state,
                    c.user,
                    &Event::ConversationReset {
                        session_id: c.session,
                        reply_to: c.turn,
                    },
                )
                .await;
            }
            return handle_error(state, job, &c, &err, Stage::Reply).await;
        }
    };

    // 5. Store the reply (once) and the feedback.
    let mut tx = db::as_user(&state.db, c.user, Some(c.org)).await?;
    sqlx::query("SELECT 1 FROM conversation_sessions WHERE id = $1 FOR UPDATE")
        .bind(c.session)
        .execute(&mut *tx)
        .await?;
    let current: Option<TurnStatus> =
        sqlx::query_scalar("SELECT status FROM conversation_turns WHERE id = $1 FOR UPDATE")
            .bind(c.turn)
            .fetch_optional(&mut *tx)
            .await?;
    if current != Some(TurnStatus::Processing) && current != Some(TurnStatus::Queued) {
        jobs::complete(&mut tx, job.id).await?;
        tx.commit().await?;
        return Ok(());
    }
    let model_version = match stt_version {
        Some(stt) => format!("{stt}; {}", feedback.model_version),
        None => feedback.model_version.clone(),
    };
    sqlx::query(
        "UPDATE conversation_turns
         SET status = 'done', grammar_issues = $2, feedback = $3, model_version = $4, error_code = NULL,
             updated_at = now()
         WHERE id = $1",
    )
    .bind(c.turn)
    .bind(SqlJson(&feedback.grammar_issues))
    .bind(Some(feedback.comment.clone()).filter(|s| !s.is_empty()))
    .bind(&model_version)
    .execute(&mut *tx)
    .await?;
    let assistant = turns::insert(
        &mut tx,
        c.session,
        c.org,
        c.user,
        TurnRole::Assistant,
        None,
        TurnStatus::Done,
        &reply,
        Some(c.turn),
        None,
        Some(&feedback.model_version),
    )
    .await?;
    let user_turn = turns::find(&mut tx, c.turn, c.user).await?;
    jobs::complete(&mut tx, job.id).await?;
    tx.commit().await?;
    if let Some(user_turn) = user_turn {
        realtime::publish(
            state,
            c.user,
            &Event::ConversationReply {
                session_id: c.session,
                user_turn,
                assistant_turn: assistant,
            },
        )
        .await;
    }
    Ok(())
}

/// Streams the reply; `Err((error, deltas_were_published))`.
async fn stream_reply(
    state: &AppState,
    c: &ReplyCtx,
    input: ReplyInput,
) -> Result<(String, TurnFeedback), (AiError, bool)> {
    let mut stream = state.conversation_ai.reply(input).await.map_err(|e| (e, false))?;
    let mut text = String::new();
    while let Some(event) = stream.next().await {
        match event {
            Ok(ReplyEvent::Delta(delta)) => {
                text.push_str(&delta);
                realtime::publish(
                    state,
                    c.user,
                    &Event::ConversationDelta {
                        session_id: c.session,
                        reply_to: c.turn,
                        delta,
                    },
                )
                .await;
            }
            Ok(ReplyEvent::Feedback(f)) => {
                let text = text.trim().to_owned();
                if text.is_empty() {
                    return Err((AiError::Transient("empty reply".into()), false));
                }
                return Ok((text, f));
            }
            Err(err) => return Err((err, !text.is_empty())),
        }
    }
    Err((
        AiError::Transient("reply stream ended without feedback".into()),
        !text.is_empty(),
    ))
}

async fn set_status(tx: &mut Tx, turn: Uuid, status: TurnStatus) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE conversation_turns SET status = $2, updated_at = now() WHERE id = $1")
        .bind(turn)
        .bind(status)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn handle_error(
    state: &AppState,
    job: &ClaimedJob,
    c: &ReplyCtx,
    err: &AiError,
    stage: Stage,
) -> anyhow::Result<()> {
    let message = err.to_string();
    match jobs::decide(err, job.attempts, job.max_attempts, job.age()) {
        Decision::Retry { delay, refund } => {
            tracing::warn!(job = %job.id, error = %message, ?delay, "conversation reply retry scheduled");
            let mut tx = db::as_user(&state.db, c.user, Some(c.org)).await?;
            set_status(&mut tx, c.turn, TurnStatus::Queued).await?;
            jobs::retry(&mut tx, job.id, delay, refund, &message).await?;
            tx.commit().await?;
            Ok(())
        }
        Decision::Fail(code) => fail(state, job, c, turn_error(code, stage), &message).await,
    }
}

/// Marks the user turn failed for good and tells the app.
async fn fail(
    state: &AppState,
    job: &ClaimedJob,
    c: &ReplyCtx,
    code: TurnError,
    message: &str,
) -> anyhow::Result<()> {
    tracing::warn!(job = %job.id, error = %message, ?code, "conversation turn failed");
    let mut tx = db::as_user(&state.db, c.user, Some(c.org)).await?;
    sqlx::query(
        "UPDATE conversation_turns SET status = 'failed', error_code = $2, updated_at = now() WHERE id = $1",
    )
    .bind(c.turn)
    .bind(code)
    .execute(&mut *tx)
    .await?;
    let turn: Option<ConversationTurn> = turns::find(&mut tx, c.turn, c.user).await?;
    if code == TurnError::NoSpeech {
        jobs::complete(&mut tx, job.id).await?;
    } else {
        jobs::fail(&mut tx, job.id, message).await?;
    }
    tx.commit().await?;
    if let Some(turn) = turn {
        realtime::publish(
            state,
            c.user,
            &Event::ConversationFailed {
                session_id: c.session,
                turn,
            },
        )
        .await;
    }
    Ok(())
}
