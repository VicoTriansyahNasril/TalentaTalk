//! `/v1/conversations*` — start a conversation or interview, read it, list history, end it.

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::types::Json as SqlJson;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{
    ConversationKind, ConversationStatus, MAX_TURN_AUDIO_BYTES, SUMMARY_JOB, TEMPLATE_MODEL,
    ai::GrammarIssue,
    turns::{self, ConversationTurn, TurnRole, TurnStatus},
};
use crate::{
    auth::extract::AuthUser,
    db::{self, Tx},
    error::ApiError,
    materials::TopicLevel,
    pagination::{Page, clamp_limit},
    practice::attempts::practising_org,
    state::AppState,
};

/// Interview questions snapshotted into one session.
pub const MAX_INTERVIEW_QUESTIONS: i64 = 5;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/conversations", get(list).post(start))
        .route("/conversations/{id}", get(detail))
        .route(
            "/conversations/{id}/turns",
            post(super::submit::submit).layer(DefaultBodyLimit::max(MAX_TURN_AUDIO_BYTES + 64 * 1024)),
        )
        .route("/conversations/{id}/end", post(end))
}

/// One conversation or interview without its turns (history rows).
#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ConversationSummary {
    pub id: Uuid,
    pub kind: ConversationKind,
    /// `null` for interviews and when the topic was deleted later.
    pub topic_id: Option<Uuid>,
    pub title: String,
    pub level: Option<TopicLevel>,
    pub status: ConversationStatus,
    /// Messages sent by the talent.
    pub user_turns: i64,
    /// Average words per minute of the spoken turns (set when completed).
    pub avg_wpm: Option<f32>,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// LLM feedback on the whole session.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SessionFeedback {
    pub comment: String,
    pub strengths: Vec<String>,
    pub improvements: Vec<String>,
    pub model_version: String,
}

/// Summary stored when the session completes.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SessionReport {
    pub avg_wpm: Option<f32>,
    pub user_turns: i32,
    pub spoken_turns: i32,
    pub grammar_issue_count: i32,
    /// Newest first, at most 20.
    pub grammar_issues: Vec<GrammarIssue>,
    /// `null` when the AI could not produce feedback.
    pub feedback: Option<SessionFeedback>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConversationSession {
    #[serde(flatten)]
    pub summary: ConversationSummary,
    /// Topic description (conversation) or interview context.
    pub context: String,
    /// Interview questions in order (empty for conversations).
    pub questions: Vec<String>,
    /// Ordered by `seq`.
    pub turns: Vec<ConversationTurn>,
    /// Only when `status` is `completed`.
    pub report: Option<SessionReport>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct StartConversation {
    pub kind: ConversationKind,
    /// Required for `conversation`.
    pub topic_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ConversationQuery {
    pub kind: Option<ConversationKind>,
    /// Id of the last session of the previous page.
    pub cursor: Option<Uuid>,
    /// 1–100, default 20.
    pub limit: Option<i64>,
}

const SUMMARY_SQL: &str = "SELECT s.id, s.kind, s.topic_id, s.title, s.level, s.status,
        (SELECT count(*) FROM conversation_turns t WHERE t.session_id = s.id AND t.role = 'user')
          AS user_turns,
        s.avg_wpm, s.started_at, s.ended_at, s.completed_at
   FROM conversation_sessions s";

/// The caller's own session with its turns.
pub(crate) async fn load(
    tx: &mut Tx,
    id: Uuid,
    user: Uuid,
) -> Result<Option<ConversationSession>, sqlx::Error> {
    let summary: Option<ConversationSummary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SUMMARY_SQL} WHERE s.id = $1 AND s.user_id = $2"
    )))
    .bind(id)
    .bind(user)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(summary) = summary else { return Ok(None) };
    let (context, questions, report): (String, SqlJson<Vec<String>>, Option<SqlJson<SessionReport>>) =
        sqlx::query_as("SELECT context, questions, summary FROM conversation_sessions WHERE id = $1")
            .bind(id)
            .fetch_one(&mut **tx)
            .await?;
    let turns = turns::list(tx, id, user).await?;
    Ok(Some(ConversationSession {
        report: (summary.status == ConversationStatus::Completed)
            .then_some(report)
            .flatten()
            .map(|r| r.0),
        summary,
        context,
        questions: questions.0,
        turns,
    }))
}

fn opening(kind: ConversationKind, title: &str, first_question: Option<&str>) -> String {
    match kind {
        ConversationKind::Conversation => format!(
            "Hi! Let's practise talking about \"{title}\". To start, what does this topic mean in your daily work?"
        ),
        ConversationKind::Interview => format!(
            "Welcome to your mock interview. Answer as you would in a real interview. First question: {}",
            first_question.unwrap_or_default()
        ),
    }
}

async fn interview_questions(tx: &mut Tx, org: Uuid) -> Result<(Vec<String>, Vec<String>), sqlx::Error> {
    for own in [true, false] {
        let rows: Vec<(String, Option<String>)> = sqlx::query_as(
            "SELECT question, position_tag FROM interview_questions
             WHERE active AND CASE WHEN $2 THEN organization_id = $1 ELSE organization_id IS NULL END
             ORDER BY position LIMIT $3",
        )
        .bind(org)
        .bind(own)
        .bind(MAX_INTERVIEW_QUESTIONS)
        .fetch_all(&mut **tx)
        .await?;
        if !rows.is_empty() {
            let mut tags: Vec<String> = rows.iter().filter_map(|r| r.1.clone()).collect();
            tags.dedup();
            return Ok((rows.into_iter().map(|r| r.0).collect(), tags));
        }
    }
    Ok((Vec::new(), Vec::new()))
}

/// Starts a conversation on a catalog topic, or a mock interview on the organization's (else the
/// global) interview questions. The first assistant message is a template (no AI call).
#[utoipa::path(
    operation_id = "start_conversation",
    post, path = "/v1/conversations", tag = "conversation", security(("bearer" = [])),
    request_body = StartConversation,
    responses(
        (status = 201, body = ConversationSession),
        (status = 403, body = crate::error::Problem),
        (status = 404, body = crate::error::Problem, description = "Topik tidak ada / pertanyaan wawancara belum tersedia"),
        (status = 422, body = crate::error::Problem),
    )
)]
pub async fn start(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(body): Json<StartConversation>,
) -> Result<(StatusCode, Json<ConversationSession>), ApiError> {
    let org = practising_org(&auth)?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    let (topic_id, title, context, level, questions) = match body.kind {
        ConversationKind::Conversation => {
            let topic = body
                .topic_id
                .ok_or_else(|| ApiError::field("topic_id", "Pilih topik"))?;
            let (title, description, level): (String, Option<String>, TopicLevel) = sqlx::query_as(
                "SELECT title, description, level FROM conversation_topics
                 WHERE id = $1 AND (organization_id IS NULL OR organization_id = $2)",
            )
            .bind(topic)
            .bind(org)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ApiError::NotFound)?;
            let context = match description.filter(|d| !d.trim().is_empty()) {
                Some(d) => format!("{title} - {d}"),
                None => title.clone(),
            };
            (Some(topic), title, context, Some(level), Vec::new())
        }
        ConversationKind::Interview => {
            let (questions, tags) = interview_questions(&mut tx, org).await?;
            if questions.is_empty() {
                return Err(ApiError::NotFoundDetail(
                    "Pertanyaan wawancara belum tersedia".into(),
                ));
            }
            let context = if tags.is_empty() {
                "General job interview".to_owned()
            } else {
                format!("Job interview for: {}", tags.join(", "))
            };
            (None, "Simulasi wawancara".to_owned(), context, None, questions)
        }
    };
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO conversation_sessions (organization_id, user_id, kind, topic_id, title, context, level, questions)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(org)
    .bind(auth.user_id)
    .bind(body.kind)
    .bind(topic_id)
    .bind(&title)
    .bind(&context)
    .bind(level)
    .bind(SqlJson(&questions))
    .fetch_one(&mut *tx)
    .await?;
    turns::insert(
        &mut tx,
        id,
        org,
        auth.user_id,
        TurnRole::Assistant,
        None,
        TurnStatus::Done,
        &opening(body.kind, &title, questions.first().map(String::as_str)),
        None,
        None,
        Some(TEMPLATE_MODEL),
    )
    .await?;
    let session = load(&mut tx, id, auth.user_id).await?.ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(session)))
}

/// The caller's own conversations and interviews, newest first.
#[utoipa::path(
    operation_id = "list_conversations",
    get, path = "/v1/conversations", tag = "conversation", security(("bearer" = [])),
    params(ConversationQuery),
    responses((status = 200, body = Page<ConversationSummary>), (status = 403, body = crate::error::Problem))
)]
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<ConversationQuery>,
) -> Result<Json<Page<ConversationSummary>>, ApiError> {
    practising_org(&auth)?;
    let limit = clamp_limit(q.limit);
    let mut tx = db::scoped(&state.db, &auth).await?;
    let rows: Vec<ConversationSummary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SUMMARY_SQL}
         WHERE s.user_id = $1 AND ($2::text IS NULL OR s.kind = $2) AND ($3::uuid IS NULL OR s.id < $3)
         ORDER BY s.id DESC LIMIT $4"
    )))
    .bind(auth.user_id)
    .bind(q.kind)
    .bind(q.cursor)
    .bind(limit + 1)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(Page::from_rows(rows, limit, |s| s.id)))
}

/// One own session with all turns (and the report once completed).
#[utoipa::path(
    operation_id = "get_conversation",
    get, path = "/v1/conversations/{id}", tag = "conversation", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 200, body = ConversationSession), (status = 404, body = crate::error::Problem))
)]
pub async fn detail(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<ConversationSession>, ApiError> {
    practising_org(&auth)?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    let session = load(&mut tx, id, auth.user_id).await?.ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(Json(session))
}

/// Ends the session; the summary is produced in the background (`summarizing` → `completed`).
/// Idempotent.
#[utoipa::path(
    operation_id = "end_conversation",
    post, path = "/v1/conversations/{id}/end", tag = "conversation", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 200, body = ConversationSession), (status = 404, body = crate::error::Problem))
)]
pub async fn end(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<ConversationSession>, ApiError> {
    let org = practising_org(&auth)?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    let status: ConversationStatus = sqlx::query_scalar(
        "SELECT status FROM conversation_sessions WHERE id = $1 AND user_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(auth.user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    let queued = status == ConversationStatus::Active;
    if queued {
        sqlx::query(
            "UPDATE conversation_sessions SET status = 'summarizing', ended_at = now(), updated_at = now()
             WHERE id = $1",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO jobs (organization_id, kind, payload) VALUES ($1, $2, $3)")
            .bind(org)
            .bind(SUMMARY_JOB)
            .bind(json!({ "session_id": id, "user_id": auth.user_id }))
            .execute(&mut *tx)
            .await?;
    }
    let session = load(&mut tx, id, auth.user_id).await?.ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    if queued {
        state.jobs_wake.notify_one();
    }
    Ok(Json(session))
}
