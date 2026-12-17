//! Retention sweeper: deletes finished jobs and expired recordings in every organization
//! (scores, transcripts and history stay). Runs hourly next to the job runner and once via
//! `talentatalk-api purge-expired`.

use std::time::Duration;

use chrono::Utc;
use tokio::task::JoinHandle;

use crate::{config::RetentionConfig, state::AppState};

/// Index rows deleted per table and round (objects are deleted one by one in between).
const BATCH: i32 = 500;
const INTERVAL: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PurgeReport {
    pub jobs: u64,
    pub recordings: u64,
}

pub async fn purge(state: &AppState, config: &RetentionConfig) -> anyhow::Result<PurgeReport> {
    let now = Utc::now();
    let days = |d: u32| chrono::Duration::days(i64::from(d));
    let jobs: i64 = sqlx::query_scalar("SELECT purge_jobs($1, $2)")
        .bind(now - days(config.job_days))
        .bind(now - days(config.failed_job_days))
        .fetch_one(&state.db)
        .await?;
    let mut report = PurgeReport {
        jobs: u64::try_from(jobs).unwrap_or(0),
        recordings: 0,
    };
    if config.audio_days == 0 {
        return Ok(report);
    }
    let before = now - days(config.audio_days);
    loop {
        // Rows are deleted in the transaction, objects before it commits: an object failure
        // rolls the rows back, so nothing is left pointing at nothing by our doing.
        let mut tx = state.db.begin().await?;
        let keys: Vec<Option<String>> = sqlx::query_scalar("SELECT object_key FROM purge_audio($1, $2)")
            .bind(before)
            .bind(BATCH)
            .fetch_all(&mut *tx)
            .await?;
        for key in keys.iter().flatten() {
            state.store.delete(key).await?;
        }
        tx.commit().await?;
        report.recordings += keys.len() as u64;
        if keys.len() < BATCH as usize {
            break;
        }
    }
    Ok(report)
}

/// Hourly sweeper (first run a minute after start).
pub fn spawn(state: AppState) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick =
            tokio::time::interval_at(tokio::time::Instant::now() + Duration::from_secs(60), INTERVAL);
        loop {
            tick.tick().await;
            let config = state.config.retention.clone();
            match purge(&state, &config).await {
                Ok(report) => tracing::info!(
                    jobs = report.jobs,
                    recordings = report.recordings,
                    "retention sweep"
                ),
                Err(err) => tracing::warn!(error = ?err, "retention sweep failed"),
            }
        }
    })
}
