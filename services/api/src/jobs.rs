//! Postgres-backed job runner (design §5.4). Jobs are claimed with `claim_jobs()`
//! (`FOR UPDATE SKIP LOCKED` + lease), then each job is handled inside RLS-scoped transactions
//! for its organization. Processing is at-least-once: a crashed runner's lease expires and the
//! job is claimed again, so handlers must be idempotent.

use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::Value;
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::{
    conversation,
    db::Tx,
    practice::{attempts::AttemptError, score_job},
    scoring::ScoreError,
    state::AppState,
};

/// A claimed job is invisible to other runners for this long.
pub const LEASE_SECS: i32 = 60;
/// While the AI service is unreachable, a job waits (without consuming retries) this long.
pub const MAX_UNAVAILABLE_AGE: Duration = Duration::from_secs(30 * 60);
pub const MAX_BACKOFF: Duration = Duration::from_secs(60);
const IDLE_POLL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ClaimedJob {
    pub id: Uuid,
    pub organization_id: Option<Uuid>,
    pub kind: String,
    pub payload: Value,
    /// Including the current one.
    pub attempts: i32,
    pub max_attempts: i32,
    pub created_at: DateTime<Utc>,
}

impl ClaimedJob {
    pub fn age(&self) -> Duration {
        (Utc::now() - self.created_at).to_std().unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Queue again after `delay`; `refund` gives the attempt back (the AI was unreachable).
    Retry {
        delay: Duration,
        refund: bool,
    },
    Fail(AttemptError),
}

/// `min(2^attempts, 60)` seconds.
pub fn backoff(attempts: i32) -> Duration {
    let exp = u32::try_from(attempts.clamp(0, 6)).unwrap_or(6);
    Duration::from_secs(2u64.pow(exp)).min(MAX_BACKOFF)
}

/// What to do after a failed scoring call.
pub fn decide(err: &ScoreError, attempts: i32, max_attempts: i32, age: Duration) -> Decision {
    match err {
        ScoreError::Rejected(_) => Decision::Fail(AttemptError::AudioInvalid),
        ScoreError::Unavailable(_) if age >= MAX_UNAVAILABLE_AGE => {
            Decision::Fail(AttemptError::AiUnavailable)
        }
        // Back off with the job's age, so a long outage is polled every minute at most.
        ScoreError::Unavailable(_) => Decision::Retry {
            delay: (age / 2).clamp(Duration::from_secs(2), MAX_BACKOFF),
            refund: true,
        },
        ScoreError::Transient(_) if attempts >= max_attempts => Decision::Fail(AttemptError::ScoringFailed),
        ScoreError::Transient(_) => Decision::Retry {
            delay: backoff(attempts),
            refund: false,
        },
    }
}

/// A running job renews its lease this often (a third of the lease).
pub const RENEW_EVERY: Duration = Duration::from_secs(LEASE_SECS as u64 / 3);

async fn claim(state: &AppState, limit: usize) -> Result<Vec<ClaimedJob>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, organization_id, kind, payload, attempts, max_attempts, created_at
         FROM claim_jobs($1, $2)",
    )
    .bind(i32::try_from(limit).unwrap_or(i32::MAX))
    .bind(LEASE_SECS)
    .fetch_all(&state.db)
    .await
}

async fn handle(state: &AppState, job: &ClaimedJob) -> anyhow::Result<()> {
    match job.kind.as_str() {
        score_job::KIND => score_job::process(state, job).await,
        conversation::reply_job::KIND => conversation::reply_job::process(state, job).await,
        conversation::summary_job::KIND => conversation::summary_job::process(state, job).await,
        other => Err(anyhow::anyhow!("unknown job kind {other}")),
    }
}

/// Extends the lease of this claim; `false` when the job is no longer ours.
pub async fn renew_lease(state: &AppState, job: &ClaimedJob) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT extend_job_lease($1, $2, $3)")
        .bind(job.id)
        .bind(job.attempts)
        .bind(LEASE_SECS)
        .fetch_one(&state.db)
        .await
}

/// Processes one claimed job, renewing its lease while the handler runs.
async fn process(state: &AppState, job: ClaimedJob) {
    let work = handle(state, &job);
    tokio::pin!(work);
    let mut renew = tokio::time::interval_at(tokio::time::Instant::now() + RENEW_EVERY, RENEW_EVERY);
    let result = loop {
        tokio::select! {
            result = &mut work => break result,
            _ = renew.tick() => match renew_lease(state, &job).await {
                Ok(true) => {}
                Ok(false) => tracing::warn!(job = %job.id, "lease lost; another runner may repeat this job"),
                Err(err) => tracing::warn!(job = %job.id, error = %err, "lease renewal failed"),
            },
        }
    };
    if let Err(err) = result {
        // The lease expires and the job is claimed again.
        tracing::error!(job = %job.id, error = ?err, "job processing failed");
    }
}

/// Claims up to `limit` due jobs and processes them concurrently; returns how many were claimed.
/// Deterministic single pass for tests and tools; the service uses [`spawn`].
pub async fn run_once(state: &AppState, limit: i64) -> anyhow::Result<usize> {
    let jobs = claim(state, usize::try_from(limit).unwrap_or(0)).await?;
    let n = jobs.len();
    futures::future::join_all(jobs.into_iter().map(|job| process(state, job))).await;
    Ok(n)
}

/// Handle of the background runner.
pub struct Runner {
    stop: tokio::sync::watch::Sender<Option<Duration>>,
    handle: JoinHandle<()>,
}

impl Runner {
    /// Stops claiming, waits up to `grace` for in-flight jobs, then abandons the rest (their
    /// leases expire and another runner picks them up).
    pub async fn shutdown(self, grace: Duration) {
        let _ = self.stop.send(Some(grace));
        let _ = self.handle.await;
    }

    /// Stops at once without waiting (tests).
    pub fn abort(&self) {
        self.handle.abort();
    }
}

/// Background runner: keeps up to `concurrency` jobs in flight. Whenever a slot is free it
/// claims the next due jobs at once (a slow job never holds back the others); when idle it
/// sleeps until a submission wakes it (`state.jobs_wake`) or a second passes.
pub fn spawn(state: AppState, concurrency: usize) -> Runner {
    let concurrency = concurrency.max(1);
    let (stop, mut stopped) = tokio::sync::watch::channel(None::<Duration>);
    let handle = tokio::spawn(async move {
        tracing::info!(concurrency, "job runner started");
        let mut tasks = tokio::task::JoinSet::new();
        loop {
            while tasks.try_join_next().is_some() {}
            if stopped.borrow().is_some() {
                break;
            }
            let free = concurrency - tasks.len();
            let claimed = if free == 0 {
                Vec::new()
            } else {
                match claim(&state, free).await {
                    Ok(jobs) => jobs,
                    Err(err) => {
                        tracing::warn!(error = %err, "job claim failed");
                        tokio::select! {
                            _ = stopped.changed() => {}
                            () = tokio::time::sleep(IDLE_POLL) => {}
                        }
                        continue;
                    }
                }
            };
            if !claimed.is_empty() {
                for job in claimed {
                    let state = state.clone();
                    tasks.spawn(async move { process(&state, job).await });
                }
                continue;
            }
            // Full or idle: wait for a finished job, a submission, the poll interval or stop.
            tokio::select! {
                Some(_) = tasks.join_next(), if !tasks.is_empty() => {}
                () = state.jobs_wake.notified(), if free > 0 => {}
                () = tokio::time::sleep(IDLE_POLL), if free > 0 => {}
                _ = stopped.changed() => {}
            }
        }
        let grace = stopped.borrow().unwrap_or_default();
        if tokio::time::timeout(grace, async { while tasks.join_next().await.is_some() {} })
            .await
            .is_err()
        {
            tracing::warn!(left = tasks.len(), "shutdown grace elapsed; abandoning jobs");
            tasks.abort_all();
        }
        tracing::info!("job runner stopped");
    });
    Runner { stop, handle }
}

pub async fn complete(tx: &mut Tx, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE jobs SET status = 'done', locked_until = NULL, last_error = NULL, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn retry(
    tx: &mut Tx,
    id: Uuid,
    delay: Duration,
    refund: bool,
    error: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE jobs SET status = 'queued', locked_until = NULL,
                run_after = now() + make_interval(secs => $2),
                attempts = attempts - CASE WHEN $3 THEN 1 ELSE 0 END,
                last_error = $4, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(delay.as_secs_f64())
    .bind(refund)
    .bind(error)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn fail(tx: &mut Tx, id: Uuid, error: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE jobs SET status = 'failed', locked_until = NULL, last_error = $2, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(error)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unavailable() -> ScoreError {
        ScoreError::Unavailable("down".into())
    }

    fn transient() -> ScoreError {
        ScoreError::Transient("boom".into())
    }

    #[test]
    fn unavailable_refunds_until_max_age() {
        assert_eq!(
            decide(&unavailable(), 5, 5, Duration::from_secs(1)),
            Decision::Retry {
                delay: Duration::from_secs(2),
                refund: true
            }
        );
        assert_eq!(
            decide(&unavailable(), 1, 5, Duration::from_secs(600)),
            Decision::Retry {
                delay: MAX_BACKOFF,
                refund: true
            }
        );
        assert_eq!(
            decide(&unavailable(), 1, 5, MAX_UNAVAILABLE_AGE),
            Decision::Fail(AttemptError::AiUnavailable)
        );
    }

    #[test]
    fn transient_consumes_attempts() {
        assert_eq!(
            decide(&transient(), 1, 5, Duration::ZERO),
            Decision::Retry {
                delay: Duration::from_secs(2),
                refund: false
            }
        );
        assert_eq!(
            decide(&transient(), 5, 5, Duration::ZERO),
            Decision::Fail(AttemptError::ScoringFailed)
        );
    }

    #[test]
    fn rejected_fails_immediately() {
        assert_eq!(
            decide(&ScoreError::Rejected("bad".into()), 1, 5, Duration::ZERO),
            Decision::Fail(AttemptError::AudioInvalid)
        );
    }

    #[test]
    fn backoff_is_capped() {
        assert_eq!(backoff(1), Duration::from_secs(2));
        assert_eq!(backoff(3), Duration::from_secs(8));
        assert_eq!(backoff(10), MAX_BACKOFF);
        assert_eq!(backoff(-1), Duration::from_secs(1));
    }
}
