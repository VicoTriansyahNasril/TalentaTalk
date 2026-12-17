//! `GET /v1/analytics/overview` — the org admin dashboard. Counts talents only (org admins who
//! practise are left out); materials count what the organization can use (own + global).

use axum::{Json, extract::State};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{TIME_ZONE, history::HistoryKind, stats::DAILY_DAYS};
use crate::{auth::extract::AuthUser, db, error::ApiError, state::AppState};

/// Minimum scored practice attempts (last 30 days) to appear in [`AnalyticsOverview::top_scoring`].
pub const MIN_SCORED_ATTEMPTS: i64 = 3;
const TOP: i64 = 5;
const RECENT: i64 = 10;

#[derive(Debug, Serialize, ToSchema)]
pub struct AnalyticsOverview {
    pub totals: Totals,
    /// Talents with any activity in the last 7 days.
    pub active_learners_7d: i64,
    /// The last 14 days, oldest first (Asia/Jakarta).
    pub activity: Vec<DailyActivity>,
    /// Newest first.
    pub recent: Vec<RecentActivity>,
    /// Most activities in the last 30 days.
    pub top_active: Vec<ActiveLearner>,
    /// Highest average practice score in the last 30 days (at least 3 scored attempts).
    pub top_scoring: Vec<ScoringLearner>,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct Totals {
    pub talents: i64,
    pub active_talents: i64,
    /// Materials the organization can use: own and global (exam sets and questions: active only).
    pub pronunciation_items: i64,
    pub exam_sets: i64,
    pub conversation_topics: i64,
    pub interview_questions: i64,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct DailyActivity {
    pub date: NaiveDate,
    pub practice: i64,
    pub exams: i64,
    pub conversations: i64,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct RecentActivity {
    /// Attempt, exam session or conversation session id.
    pub id: Uuid,
    pub talent_id: Uuid,
    pub talent_name: String,
    pub kind: HistoryKind,
    pub title: String,
    pub status: String,
    pub score: Option<f32>,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ActiveLearner {
    pub talent_id: Uuid,
    pub name: String,
    pub activities: i64,
    pub last_active_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ScoringLearner {
    pub talent_id: Uuid,
    pub name: String,
    /// One decimal.
    pub average_score: f32,
    pub scored_attempts: i64,
}

/// Activity rows of the organization's talents with their kind.
const EVENTS: &str = "
    SELECT a.id, a.user_id, 'practice'::text AS kind, a.target_text AS title, a.status, a.score,
           a.created_at AS at
      FROM pronunciation_attempts a WHERE a.organization_id = $1 AND a.origin = 'practice'
    UNION ALL
    SELECT e.id, e.user_id, e.purpose, e.title, e.status, e.score, e.started_at
      FROM exam_sessions e WHERE e.organization_id = $1
    UNION ALL
    SELECT c.id, c.user_id, c.kind, c.title, c.status, NULL::real, c.started_at
      FROM conversation_sessions c WHERE c.organization_id = $1";

/// Talents of the organization (deactivated included: their history still counts).
const TALENTS: &str =
    "SELECT m.user_id FROM org_memberships m WHERE m.organization_id = $1 AND m.role = 'talent'";

/// Dashboard numbers for the caller's organization (org admins only).
#[utoipa::path(
    operation_id = "get_analytics_overview",
    get, path = "/v1/analytics/overview", tag = "progress", security(("bearer" = [])),
    responses((status = 200, body = AnalyticsOverview), (status = 403, body = crate::error::Problem))
)]
pub async fn overview(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<AnalyticsOverview>, ApiError> {
    let org = auth.require_org_admin()?;
    let mut tx = db::scoped(&state.db, &auth).await?;

    let totals: Totals = sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM org_memberships WHERE organization_id = $1 AND role = 'talent') AS talents,
           (SELECT count(*) FROM org_memberships
             WHERE organization_id = $1 AND role = 'talent' AND disabled_at IS NULL) AS active_talents,
           (SELECT count(*) FROM pronunciation_items
             WHERE organization_id = $1 OR organization_id IS NULL) AS pronunciation_items,
           (SELECT count(*) FROM exam_sets
             WHERE (organization_id = $1 OR organization_id IS NULL) AND active) AS exam_sets,
           (SELECT count(*) FROM conversation_topics
             WHERE organization_id = $1 OR organization_id IS NULL) AS conversation_topics,
           (SELECT count(*) FROM interview_questions
             WHERE (organization_id = $1 OR organization_id IS NULL) AND active) AS interview_questions",
    )
    .bind(org)
    .fetch_one(&mut *tx)
    .await?;

    let active_learners_7d: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(DISTINCT ev.user_id) FROM ({EVENTS}) ev
         WHERE ev.user_id IN ({TALENTS}) AND ev.at >= now() - interval '7 days'"
    )))
    .bind(org)
    .fetch_one(&mut *tx)
    .await?;

    let activity: Vec<DailyActivity> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "WITH days AS (
           SELECT generate_series((now() AT TIME ZONE $2)::date - ($3::int - 1),
                                  (now() AT TIME ZONE $2)::date, interval '1 day')::date AS date
         ), ev AS (
           SELECT (ev.at AT TIME ZONE $2)::date AS date, ev.kind FROM ({EVENTS}) ev
            WHERE ev.user_id IN ({TALENTS}) AND ev.at >= now() - make_interval(days => $3::int + 1)
         )
         SELECT d.date,
                count(ev.kind) FILTER (WHERE ev.kind = 'practice') AS practice,
                count(ev.kind) FILTER (WHERE ev.kind IN ('exam', 'placement')) AS exams,
                count(ev.kind) FILTER (WHERE ev.kind IN ('conversation', 'interview')) AS conversations
           FROM days d LEFT JOIN ev ON ev.date = d.date
          GROUP BY d.date ORDER BY d.date"
    )))
    .bind(org)
    .bind(TIME_ZONE)
    .bind(DAILY_DAYS as i32)
    .fetch_all(&mut *tx)
    .await?;

    let recent: Vec<RecentActivity> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT ev.id, ev.user_id AS talent_id, u.name AS talent_name, ev.kind, ev.title, ev.status,
                ev.score, ev.at
           FROM ({EVENTS}) ev JOIN users u ON u.id = ev.user_id
          WHERE ev.user_id IN ({TALENTS})
          ORDER BY ev.at DESC, ev.id DESC LIMIT $2"
    )))
    .bind(org)
    .bind(RECENT)
    .fetch_all(&mut *tx)
    .await?;

    let top_active: Vec<ActiveLearner> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT ev.user_id AS talent_id, u.name, count(*) AS activities, max(ev.at) AS last_active_at
           FROM ({EVENTS}) ev JOIN users u ON u.id = ev.user_id
          WHERE ev.user_id IN ({TALENTS}) AND ev.at >= now() - interval '30 days'
          GROUP BY ev.user_id, u.name
          ORDER BY activities DESC, last_active_at DESC LIMIT $2"
    )))
    .bind(org)
    .bind(TOP)
    .fetch_all(&mut *tx)
    .await?;

    let top_scoring: Vec<ScoringLearner> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT a.user_id AS talent_id, u.name,
                (round(avg(a.score)::numeric, 1))::real AS average_score, count(*) AS scored_attempts
           FROM pronunciation_attempts a JOIN users u ON u.id = a.user_id
          WHERE a.organization_id = $1 AND a.origin = 'practice' AND a.status = 'done'
            AND a.score IS NOT NULL AND a.created_at >= now() - interval '30 days'
            AND a.user_id IN ({TALENTS})
          GROUP BY a.user_id, u.name
         HAVING count(*) >= $2
          ORDER BY average_score DESC, scored_attempts DESC LIMIT $3"
    )))
    .bind(org)
    .bind(MIN_SCORED_ATTEMPTS)
    .bind(TOP)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Json(AnalyticsOverview {
        totals,
        active_learners_7d,
        activity,
        recent,
        top_active,
        top_scoring,
    }))
}
