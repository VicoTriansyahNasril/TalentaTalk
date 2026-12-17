//! Statistics of one user in one organization.

use chrono::{DateTime, Days, NaiveDate, Utc};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use super::TIME_ZONE;
use crate::{assessment::placement::PlacementState, db::Tx, materials::TopicLevel};

/// Days in [`ActivityStats::daily`].
pub const DAILY_DAYS: u64 = 14;

#[derive(Debug, Serialize, ToSchema)]
pub struct ProgressStats {
    pub placement: PlacementSnapshot,
    pub practice: PracticeStats,
    pub exams: ExamStats,
    pub conversations: ConversationStats,
    pub activity: ActivityStats,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PlacementSnapshot {
    pub status: PlacementState,
    /// Current starting level (`beginner` after a skip).
    pub level: Option<TopicLevel>,
    pub score: Option<f32>,
}

/// Free practice (exam answers are counted in [`ExamStats`]).
#[derive(Debug, Serialize, ToSchema)]
pub struct PracticeStats {
    /// Attempts with a score.
    pub scored: i64,
    /// Average score of scored attempts (0–100, one decimal).
    pub average_score: Option<f32>,
    pub best_score: Option<f32>,
}

/// Completed exams (placement pre-tests excluded).
#[derive(Debug, Serialize, ToSchema)]
pub struct ExamStats {
    pub completed: i64,
    pub average_score: Option<f32>,
    pub best_score: Option<f32>,
    pub latest_score: Option<f32>,
}

/// Completed conversations and interviews.
#[derive(Debug, Serialize, ToSchema)]
pub struct ConversationStats {
    pub conversations: i64,
    pub interviews: i64,
    /// Average of the sessions' speaking speed (words per minute; spoken sessions only).
    pub average_wpm: Option<f32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ActivityStats {
    /// Days with at least one activity in the last 30 days (today included).
    pub active_days_30: i64,
    /// Consecutive active days ending today (or yesterday, when today has nothing yet).
    pub streak_days: i64,
    pub last_active_at: Option<DateTime<Utc>>,
    /// The last 14 days, oldest first, in Asia/Jakarta time.
    pub daily: Vec<DailyCount>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct DailyCount {
    pub date: NaiveDate,
    /// Practice attempts + exams started + conversations started.
    pub count: i64,
}

/// Activity rows of one user: free practice attempts, exam sessions and conversation sessions.
pub(crate) const EVENTS_SQL: &str = "
    SELECT a.organization_id, a.user_id, a.created_at AS at FROM pronunciation_attempts a
     WHERE a.origin = 'practice'
    UNION ALL
    SELECT e.organization_id, e.user_id, e.started_at FROM exam_sessions e
    UNION ALL
    SELECT c.organization_id, c.user_id, c.started_at FROM conversation_sessions c";

fn round1(v: Option<f64>) -> Option<f32> {
    v.map(|v| ((v * 10.0).round() / 10.0) as f32)
}

pub async fn load(tx: &mut Tx, org: Uuid, user: Uuid) -> Result<ProgressStats, sqlx::Error> {
    let placement: Option<(PlacementState, TopicLevel, Option<f32>)> = sqlx::query_as(
        "SELECT status, level, score FROM placement_tests
         WHERE organization_id = $1 AND user_id = $2
         ORDER BY (status = 'completed') DESC, id DESC LIMIT 1",
    )
    .bind(org)
    .bind(user)
    .fetch_optional(&mut **tx)
    .await?;
    let placement = match placement {
        Some((status, level, score)) => PlacementSnapshot {
            status,
            level: Some(level),
            score,
        },
        None => PlacementSnapshot {
            status: PlacementState::None,
            level: None,
            score: None,
        },
    };

    let (scored, avg, best): (i64, Option<f64>, Option<f32>) = sqlx::query_as(
        "SELECT count(*), avg(score)::float8, max(score) FROM pronunciation_attempts
         WHERE organization_id = $1 AND user_id = $2 AND origin = 'practice'
           AND status = 'done' AND score IS NOT NULL",
    )
    .bind(org)
    .bind(user)
    .fetch_one(&mut **tx)
    .await?;
    let practice = PracticeStats {
        scored,
        average_score: round1(avg),
        best_score: best,
    };

    let (completed, avg, best, latest): (i64, Option<f64>, Option<f32>, Option<f32>) = sqlx::query_as(
        "SELECT count(*), avg(score)::float8, max(score),
                (array_agg(score ORDER BY completed_at DESC, id DESC))[1]
         FROM exam_sessions
         WHERE organization_id = $1 AND user_id = $2 AND purpose = 'exam' AND status = 'completed'",
    )
    .bind(org)
    .bind(user)
    .fetch_one(&mut **tx)
    .await?;
    let exams = ExamStats {
        completed,
        average_score: round1(avg),
        best_score: best,
        latest_score: latest,
    };

    let (conversations, interviews, wpm): (i64, i64, Option<f64>) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE kind = 'conversation'), count(*) FILTER (WHERE kind = 'interview'),
                avg(avg_wpm)::float8
         FROM conversation_sessions
         WHERE organization_id = $1 AND user_id = $2 AND status = 'completed'",
    )
    .bind(org)
    .bind(user)
    .fetch_one(&mut **tx)
    .await?;
    let conversations = ConversationStats {
        conversations,
        interviews,
        average_wpm: round1(wpm),
    };

    let today: NaiveDate = sqlx::query_scalar("SELECT (now() AT TIME ZONE $1)::date")
        .bind(TIME_ZONE)
        .fetch_one(&mut **tx)
        .await?;
    let days: Vec<(NaiveDate, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT (ev.at AT TIME ZONE $3)::date AS day, count(*) FROM ({EVENTS_SQL}) ev
         WHERE ev.organization_id = $1 AND ev.user_id = $2
         GROUP BY day ORDER BY day DESC LIMIT 400"
    )))
    .bind(org)
    .bind(user)
    .bind(TIME_ZONE)
    .fetch_all(&mut **tx)
    .await?;
    let last_active_at: Option<DateTime<Utc>> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT max(ev.at) FROM ({EVENTS_SQL}) ev WHERE ev.organization_id = $1 AND ev.user_id = $2"
    )))
    .bind(org)
    .bind(user)
    .fetch_one(&mut **tx)
    .await?;

    Ok(ProgressStats {
        placement,
        practice,
        exams,
        conversations,
        activity: activity(today, &days, last_active_at),
    })
}

/// Builds the activity block from per-day counts (any order).
pub fn activity(
    today: NaiveDate,
    days: &[(NaiveDate, i64)],
    last_active_at: Option<DateTime<Utc>>,
) -> ActivityStats {
    let count_on = |d: NaiveDate| days.iter().find(|(day, _)| *day == d).map_or(0, |(_, n)| *n);
    let back = |n: u64| today.checked_sub_days(Days::new(n)).unwrap_or(today);
    let daily = (0..DAILY_DAYS)
        .rev()
        .map(|n| {
            let date = back(n);
            DailyCount {
                date,
                count: count_on(date),
            }
        })
        .collect();
    let start_30 = back(29);
    let active_days_30 = days
        .iter()
        .filter(|(d, n)| *n > 0 && *d >= start_30 && *d <= today)
        .count() as i64;
    // The streak may end yesterday: today is not over yet.
    let mut cursor = if count_on(today) > 0 { today } else { back(1) };
    let mut streak_days = 0;
    while count_on(cursor) > 0 {
        streak_days += 1;
        cursor = match cursor.checked_sub_days(Days::new(1)) {
            Some(d) => d,
            None => break,
        };
    }
    ActivityStats {
        active_days_30,
        streak_days,
        last_active_at,
        daily,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn streak_counts_back_from_today_or_yesterday() {
        let today = d("2026-12-17");
        let days = [(d("2026-12-17"), 2), (d("2026-12-16"), 1), (d("2026-12-14"), 4)];
        let a = activity(today, &days, None);
        assert_eq!(a.streak_days, 2);
        assert_eq!(a.active_days_30, 3);
        assert_eq!(a.daily.len(), 14);
        assert_eq!(
            a.daily.last().unwrap(),
            &DailyCount {
                date: today,
                count: 2
            }
        );
        assert_eq!(a.daily[0].date, d("2026-12-04"));
        assert_eq!(
            a.daily[10],
            DailyCount {
                date: d("2026-12-14"),
                count: 4
            }
        );

        let yesterday_only = [(d("2026-12-16"), 1), (d("2026-12-15"), 1)];
        assert_eq!(activity(today, &yesterday_only, None).streak_days, 2);
        let gap = [(d("2026-12-15"), 1)];
        assert_eq!(activity(today, &gap, None).streak_days, 0);
    }

    #[test]
    fn active_days_ignore_older_than_30() {
        let today = d("2026-12-17");
        let days = [(d("2026-11-18"), 1), (d("2026-11-17"), 1)];
        assert_eq!(activity(today, &days, None).active_days_30, 1);
        assert_eq!(activity(today, &[], None).streak_days, 0);
    }
}
