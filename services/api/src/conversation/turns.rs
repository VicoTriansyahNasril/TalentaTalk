//! Conversation turns: the stored shape and the queries shared by the handlers and jobs.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::Json as SqlJson;
use utoipa::ToSchema;
use uuid::Uuid;

use super::ai::GrammarIssue;
use crate::db::Tx;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum TurnRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum TurnInput {
    Text,
    Audio,
}

/// `queued`/`processing` = waiting for transcription and the reply; `done` = replied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum TurnStatus {
    Queued,
    Processing,
    Done,
    Failed,
}

/// Why a user turn failed: unreadable audio, nothing spoken, AI down too long, repeated errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum TurnError {
    AudioInvalid,
    NoSpeech,
    AiUnavailable,
    ReplyFailed,
}

/// One message of a conversation. User turns carry WPM (spoken) and grammar feedback once replied.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ConversationTurn {
    pub id: Uuid,
    /// 1-based order within the session.
    pub seq: i32,
    pub role: TurnRole,
    /// User turns only.
    pub input: Option<TurnInput>,
    pub status: TurnStatus,
    /// Typed or transcribed text (empty while a recording waits for transcription).
    pub text: String,
    /// Assistant turns: the user turn they answer.
    pub reply_to: Option<Uuid>,
    /// Words per minute of a spoken turn.
    pub wpm: Option<f32>,
    pub speech_seconds: Option<f32>,
    /// Length of the recording.
    pub duration_ms: Option<i32>,
    pub grammar_issues: Option<Vec<GrammarIssue>>,
    /// Short comment on the user turn (from the grammar feedback).
    pub feedback: Option<String>,
    pub model_version: Option<String>,
    pub error_code: Option<TurnError>,
    pub created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct TurnRow {
    id: Uuid,
    seq: i32,
    role: TurnRole,
    input: Option<TurnInput>,
    status: TurnStatus,
    text: String,
    reply_to: Option<Uuid>,
    wpm: Option<f32>,
    speech_seconds: Option<f32>,
    duration_ms: Option<i32>,
    grammar_issues: Option<SqlJson<Vec<GrammarIssue>>>,
    feedback: Option<String>,
    model_version: Option<String>,
    error_code: Option<TurnError>,
    created_at: DateTime<Utc>,
}

impl From<TurnRow> for ConversationTurn {
    fn from(r: TurnRow) -> Self {
        Self {
            id: r.id,
            seq: r.seq,
            role: r.role,
            input: r.input,
            status: r.status,
            text: r.text,
            reply_to: r.reply_to,
            wpm: r.wpm,
            speech_seconds: r.speech_seconds,
            duration_ms: r.duration_ms,
            grammar_issues: r.grammar_issues.map(|g| g.0),
            feedback: r.feedback,
            model_version: r.model_version,
            error_code: r.error_code,
            created_at: r.created_at,
        }
    }
}

pub(crate) const TURN_COLUMNS: &str = "id, seq, role, input, status, text, reply_to, wpm, speech_seconds,
     duration_ms, grammar_issues, feedback, model_version, error_code, created_at";

/// All turns of a session, in order.
pub async fn list(tx: &mut Tx, session: Uuid, user: Uuid) -> Result<Vec<ConversationTurn>, sqlx::Error> {
    let rows: Vec<TurnRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {TURN_COLUMNS} FROM conversation_turns WHERE session_id = $1 AND user_id = $2 ORDER BY seq"
    )))
    .bind(session)
    .bind(user)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows.into_iter().map(ConversationTurn::from).collect())
}

pub async fn find(tx: &mut Tx, id: Uuid, user: Uuid) -> Result<Option<ConversationTurn>, sqlx::Error> {
    let row: Option<TurnRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {TURN_COLUMNS} FROM conversation_turns WHERE id = $1 AND user_id = $2"
    )))
    .bind(id)
    .bind(user)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(ConversationTurn::from))
}

/// Appends a turn at the next `seq` (callers hold the session row lock).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn insert(
    tx: &mut Tx,
    session: Uuid,
    org: Uuid,
    user: Uuid,
    role: TurnRole,
    input: Option<TurnInput>,
    status: TurnStatus,
    text: &str,
    reply_to: Option<Uuid>,
    duration_ms: Option<i32>,
    model_version: Option<&str>,
) -> Result<ConversationTurn, sqlx::Error> {
    let row: TurnRow = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO conversation_turns
           (session_id, organization_id, user_id, seq, role, input, status, text, reply_to, duration_ms,
            model_version)
         VALUES ($1, $2, $3,
                 (SELECT coalesce(max(seq), 0) + 1 FROM conversation_turns WHERE session_id = $1),
                 $4, $5, $6, $7, $8, $9, $10)
         RETURNING {TURN_COLUMNS}"
    )))
    .bind(session)
    .bind(org)
    .bind(user)
    .bind(role)
    .bind(input)
    .bind(status)
    .bind(text)
    .bind(reply_to)
    .bind(duration_ms)
    .bind(model_version)
    .fetch_one(&mut **tx)
    .await?;
    Ok(row.into())
}
