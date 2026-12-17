//! One history of all sessions: free practice attempts, exams, pre-tests, conversations and
//! interviews, newest first. All ids are UUIDv7 (time ordered across tables), so one id cursor
//! pages through the merged list.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    db::Tx,
    materials::TopicLevel,
    pagination::{Page, clamp_limit},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum HistoryKind {
    Practice,
    Exam,
    Placement,
    Conversation,
    Interview,
}

/// One row of the history. Open the details with the kind's own endpoint and `id`
/// (attempt, exam session, conversation session).
#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct HistoryItem {
    pub id: Uuid,
    pub kind: HistoryKind,
    /// Practised text, exam set title or conversation topic.
    pub title: String,
    /// Status of the underlying row: attempts `queued|processing|done|failed`, exams
    /// `in_progress|scoring|completed`, conversations `active|summarizing|completed`.
    pub status: String,
    /// 0–100 (practice and exams).
    pub score: Option<f32>,
    /// Words per minute (conversations with spoken turns).
    pub wpm: Option<f32>,
    /// Placement result or conversation level.
    pub level: Option<TopicLevel>,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HistoryQuery {
    pub kind: Option<HistoryKind>,
    /// Id of the last item of the previous page.
    pub cursor: Option<Uuid>,
    /// 1–100, default 20.
    pub limit: Option<i64>,
}

pub async fn page(
    tx: &mut Tx,
    org: Uuid,
    user: Uuid,
    q: &HistoryQuery,
) -> Result<Page<HistoryItem>, sqlx::Error> {
    let limit = clamp_limit(q.limit);
    let rows: Vec<HistoryItem> = sqlx::query_as(
        "SELECT * FROM (
            SELECT a.id, 'practice'::text AS kind, a.target_text AS title, a.status, a.score,
                   NULL::real AS wpm, NULL::text AS level, a.created_at AS at
              FROM pronunciation_attempts a
             WHERE a.organization_id = $1 AND a.user_id = $2 AND a.origin = 'practice'
            UNION ALL
            SELECT e.id, e.purpose, e.title, e.status, e.score, NULL::real, e.level, e.started_at
              FROM exam_sessions e
             WHERE e.organization_id = $1 AND e.user_id = $2
            UNION ALL
            SELECT c.id, c.kind, c.title, c.status, NULL::real, c.avg_wpm, c.level, c.started_at
              FROM conversation_sessions c
             WHERE c.organization_id = $1 AND c.user_id = $2
         ) h
         WHERE ($3::text IS NULL OR h.kind = $3) AND ($4::uuid IS NULL OR h.id < $4)
         ORDER BY h.id DESC LIMIT $5",
    )
    .bind(org)
    .bind(user)
    .bind(q.kind)
    .bind(q.cursor)
    .bind(limit + 1)
    .fetch_all(&mut **tx)
    .await?;
    Ok(Page::from_rows(rows, limit, |i| i.id))
}
