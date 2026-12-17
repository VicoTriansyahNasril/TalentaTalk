//! Job handler `conversation.summary`: aggregate WPM and grammar issues, ask the AI for session
//! feedback, complete the session. Waits for a reply that is still being produced. If the AI
//! fails for good, the session completes without `feedback`.

use std::time::Duration;

use anyhow::{Context, anyhow};
use serde::Deserialize;
use sqlx::types::Json as SqlJson;
use uuid::Uuid;

use super::{
    ConversationKind, ConversationStatus,
    ai::{GrammarIssue, HistoryTurn, Speaker, SummaryInput},
    sessions::{SessionFeedback, SessionReport},
    turns::{TurnInput, TurnRole},
};
use crate::{
    db,
    jobs::{self, ClaimedJob, Decision},
    realtime::{self, Event},
    state::AppState,
};

pub const KIND: &str = super::SUMMARY_JOB;
/// Grammar issues kept in the report.
pub const MAX_REPORT_ISSUES: usize = 20;
/// How long the summary waits for a reply still in progress before ignoring it.
pub const MAX_WAIT_FOR_REPLY: Duration = Duration::from_secs(10 * 60);

#[derive(Deserialize)]
struct Payload {
    session_id: Uuid,
    user_id: Uuid,
}

/// One finished user turn: (input, text, wpm, speech seconds, grammar issues).
pub type UserTurnStats = (TurnInput, String, Option<f32>, Option<f32>, Vec<GrammarIssue>);

/// Aggregates the finished user turns (oldest first) into a report without feedback.
pub fn aggregate(turns: &[UserTurnStats]) -> SessionReport {
    let spoken: Vec<(f32, f32)> = turns
        .iter()
        .filter(|t| t.0 == TurnInput::Audio)
        .filter_map(|t| Some((t.2?, t.3?)))
        .filter(|(_, secs)| *secs > 0.0)
        .collect();
    let seconds: f32 = spoken.iter().map(|s| s.1).sum();
    // Weighted by speech time = total words / total minutes.
    let avg_wpm = (seconds > 0.0)
        .then(|| (spoken.iter().map(|(w, s)| w * s).sum::<f32>() / seconds * 10.0).round() / 10.0);
    let issues: Vec<GrammarIssue> = turns.iter().rev().flat_map(|t| t.4.iter().cloned()).collect();
    SessionReport {
        avg_wpm,
        user_turns: i32::try_from(turns.len()).unwrap_or(i32::MAX),
        spoken_turns: i32::try_from(spoken.len()).unwrap_or(i32::MAX),
        grammar_issue_count: i32::try_from(issues.len()).unwrap_or(i32::MAX),
        grammar_issues: issues.into_iter().take(MAX_REPORT_ISSUES).collect(),
        feedback: None,
    }
}

pub async fn process(state: &AppState, job: &ClaimedJob) -> anyhow::Result<()> {
    let org = job
        .organization_id
        .ok_or_else(|| anyhow!("summary job without organization"))?;
    let p: Payload = serde_json::from_value(job.payload.clone()).context("invalid summary job payload")?;

    // 1. Wait for pending replies; load the transcript.
    let mut tx = db::as_user(&state.db, p.user_id, Some(org)).await?;
    let session: Option<(ConversationStatus, ConversationKind, String)> = sqlx::query_as(
        "SELECT status, kind, context FROM conversation_sessions WHERE id = $1 AND user_id = $2 FOR UPDATE",
    )
    .bind(p.session_id)
    .bind(p.user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((status, kind, context)) = session else {
        jobs::fail(&mut tx, job.id, "session no longer exists").await?;
        tx.commit().await?;
        return Ok(());
    };
    if status != ConversationStatus::Summarizing {
        jobs::complete(&mut tx, job.id).await?;
        tx.commit().await?;
        return Ok(());
    }
    let pending: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM conversation_turns
                        WHERE session_id = $1 AND role = 'user' AND status IN ('queued', 'processing'))",
    )
    .bind(p.session_id)
    .fetch_one(&mut *tx)
    .await?;
    if pending && job.age() < MAX_WAIT_FOR_REPLY {
        jobs::retry(
            &mut tx,
            job.id,
            Duration::from_secs(2),
            true,
            "waiting for a reply",
        )
        .await?;
        tx.commit().await?;
        return Ok(());
    }
    type Row = (
        TurnRole,
        Option<TurnInput>,
        String,
        Option<f32>,
        Option<f32>,
        Option<SqlJson<Vec<GrammarIssue>>>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT role, input, text, wpm, speech_seconds, grammar_issues FROM conversation_turns
         WHERE session_id = $1 AND status = 'done' AND text <> '' ORDER BY seq",
    )
    .bind(p.session_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let stats: Vec<UserTurnStats> = rows
        .iter()
        .filter(|r| r.0 == TurnRole::User)
        .map(|r| {
            (
                r.1.unwrap_or(TurnInput::Text),
                r.2.clone(),
                r.3,
                r.4,
                r.5.as_ref().map(|g| g.0.clone()).unwrap_or_default(),
            )
        })
        .collect();
    let mut report = aggregate(&stats);

    // 2. Session feedback from the AI (skipped when the talent said nothing).
    if report.user_turns > 0 {
        let history = rows
            .into_iter()
            .map(|r| HistoryTurn {
                speaker: if r.0 == TurnRole::User {
                    Speaker::User
                } else {
                    Speaker::Assistant
                },
                text: r.2,
            })
            .collect();
        let input = SummaryInput {
            kind,
            context,
            history,
            avg_wpm: report.avg_wpm.unwrap_or(0.0),
        };
        match state.conversation_ai.summarize(input).await {
            Ok(s) => {
                report.feedback = Some(SessionFeedback {
                    comment: s.comment,
                    strengths: s.strengths,
                    improvements: s.improvements,
                    model_version: s.model_version,
                });
            }
            Err(err) => {
                let message = err.to_string();
                if let Decision::Retry { delay, refund } =
                    jobs::decide(&err, job.attempts, job.max_attempts, job.age())
                {
                    tracing::warn!(job = %job.id, error = %message, ?delay, "summary retry scheduled");
                    let mut tx = db::as_user(&state.db, p.user_id, Some(org)).await?;
                    jobs::retry(&mut tx, job.id, delay, refund, &message).await?;
                    tx.commit().await?;
                    return Ok(());
                }
                tracing::warn!(job = %job.id, error = %message, "summary without AI feedback");
            }
        }
    }

    // 3. Complete the session.
    let mut tx = db::as_user(&state.db, p.user_id, Some(org)).await?;
    let done = sqlx::query(
        "UPDATE conversation_sessions
         SET status = 'completed', avg_wpm = $2, summary = $3, completed_at = now(), updated_at = now()
         WHERE id = $1 AND status = 'summarizing'",
    )
    .bind(p.session_id)
    .bind(report.avg_wpm)
    .bind(SqlJson(&report))
    .execute(&mut *tx)
    .await?
    .rows_affected();
    jobs::complete(&mut tx, job.id).await?;
    tx.commit().await?;
    if done > 0 {
        realtime::publish(
            state,
            p.user_id,
            &Event::ConversationCompleted {
                session_id: p.session_id,
            },
        )
        .await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(m: &str) -> GrammarIssue {
        GrammarIssue {
            excerpt: m.into(),
            message: m.into(),
            suggestion: m.into(),
        }
    }

    #[test]
    fn aggregate_weights_wpm_by_speech_time_and_lists_newest_issues_first() {
        let turns: Vec<UserTurnStats> = vec![
            (
                TurnInput::Audio,
                "a".into(),
                Some(60.0),
                Some(10.0),
                vec![issue("old")],
            ),
            (TurnInput::Text, "b".into(), None, None, vec![]),
            (
                TurnInput::Audio,
                "c".into(),
                Some(120.0),
                Some(30.0),
                vec![issue("new1"), issue("new2")],
            ),
        ];
        let r = aggregate(&turns);
        assert_eq!(r.avg_wpm, Some(105.0));
        assert_eq!((r.user_turns, r.spoken_turns, r.grammar_issue_count), (3, 2, 3));
        assert_eq!(r.grammar_issues[0].message, "new1");
        assert_eq!(r.grammar_issues[2].message, "old");
    }

    #[test]
    fn aggregate_without_speech_has_no_wpm() {
        let r = aggregate(&[(TurnInput::Text, "a".into(), None, None, vec![])]);
        assert_eq!(r.avg_wpm, None);
        assert_eq!(r.spoken_turns, 0);
        let many: Vec<UserTurnStats> = (0..30)
            .map(|i| {
                (
                    TurnInput::Text,
                    "x".into(),
                    None,
                    None,
                    vec![issue(&i.to_string())],
                )
            })
            .collect();
        let r = aggregate(&many);
        assert_eq!(r.grammar_issue_count, 30);
        assert_eq!(r.grammar_issues.len(), MAX_REPORT_ISSUES);
    }
}
