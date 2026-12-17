//! Login brute-force protection: at most `MAX_FAILURES` failed logins per IP+email per window.
//! Fails open (logs a warning) when Redis is unreachable; Argon2 still makes guessing slow.

use redis::AsyncCommands;

use crate::{error::ApiError, state::AppState};

pub const MAX_FAILURES: u64 = 5;
pub const WINDOW_SECS: u64 = 15 * 60;

fn key(state: &AppState, ip: &str, email: &str) -> String {
    format!("{}:rl:login:{ip}:{email}", state.config.redis_namespace)
}

pub async fn check(state: &AppState, ip: &str, email: &str) -> Result<(), ApiError> {
    let key = key(state, ip, email);
    let result: redis::RedisResult<(Option<u64>, i64)> = async {
        let mut conn = state.redis.get_multiplexed_async_connection().await?;
        let count: Option<u64> = conn.get(&key).await?;
        let ttl: i64 = conn.ttl(&key).await?;
        Ok((count, ttl))
    }
    .await;
    match result {
        Ok((Some(count), ttl)) if count >= MAX_FAILURES => Err(ApiError::TooManyRequests {
            retry_after: u64::try_from(ttl).unwrap_or(WINDOW_SECS).max(1),
        }),
        Ok(_) => Ok(()),
        Err(err) => {
            tracing::warn!(error = %err, "rate limiter unavailable; allowing login attempt");
            Ok(())
        }
    }
}

pub async fn record_failure(state: &AppState, ip: &str, email: &str) {
    let key = key(state, ip, email);
    let result: redis::RedisResult<()> = async {
        let mut conn = state.redis.get_multiplexed_async_connection().await?;
        let count: u64 = conn.incr(&key, 1).await?;
        if count == 1 {
            let _: () = conn.expire(&key, WINDOW_SECS as i64).await?;
        }
        Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!(error = %err, "failed to record login failure");
    }
}

pub async fn reset(state: &AppState, ip: &str, email: &str) {
    let key = key(state, ip, email);
    if let Ok(mut conn) = state.redis.get_multiplexed_async_connection().await {
        let _: redis::RedisResult<()> = conn.del(&key).await;
    }
}

/// Fixed-window limiter: at most `max` hits per `window_secs` for `bucket` + `subject`
/// (e.g. AI submissions per user). Fails open when Redis is unreachable.
pub async fn hit(
    state: &AppState,
    bucket: &str,
    subject: &str,
    max: u64,
    window_secs: u64,
) -> Result<(), ApiError> {
    let key = format!("{}:rl:{bucket}:{subject}", state.config.redis_namespace);
    let result: redis::RedisResult<(u64, i64)> = async {
        let mut conn = state.redis.get_multiplexed_async_connection().await?;
        let count: u64 = conn.incr(&key, 1).await?;
        if count == 1 {
            let _: () = conn.expire(&key, window_secs as i64).await?;
        }
        let ttl: i64 = conn.ttl(&key).await?;
        Ok((count, ttl))
    }
    .await;
    match result {
        Ok((count, ttl)) if count > max => Err(ApiError::TooManyRequests {
            retry_after: u64::try_from(ttl).unwrap_or(window_secs).max(1),
        }),
        Ok(_) => Ok(()),
        Err(err) => {
            tracing::warn!(error = %err, bucket, "rate limiter unavailable; allowing request");
            Ok(())
        }
    }
}

/// Counter-style limiter, split in two so only *outcomes* count (e.g. conflicts):
/// `blocked` refuses once `subject` recorded `max` events in the window, `record` adds one.
/// Fails open when Redis is unreachable.
pub async fn blocked(state: &AppState, bucket: &str, subject: &str, max: u64) -> Result<(), ApiError> {
    let key = format!("{}:rl:{bucket}:{subject}", state.config.redis_namespace);
    let result: redis::RedisResult<(Option<u64>, i64)> = async {
        let mut conn = state.redis.get_multiplexed_async_connection().await?;
        let count: Option<u64> = conn.get(&key).await?;
        let ttl: i64 = conn.ttl(&key).await?;
        Ok((count, ttl))
    }
    .await;
    match result {
        Ok((Some(count), ttl)) if count >= max => Err(ApiError::TooManyRequests {
            retry_after: u64::try_from(ttl).unwrap_or(1).max(1),
        }),
        Ok(_) => Ok(()),
        Err(err) => {
            tracing::warn!(error = %err, bucket, "rate limiter unavailable; allowing request");
            Ok(())
        }
    }
}

pub async fn record(state: &AppState, bucket: &str, subject: &str, window_secs: u64) {
    let key = format!("{}:rl:{bucket}:{subject}", state.config.redis_namespace);
    let result: redis::RedisResult<()> = async {
        let mut conn = state.redis.get_multiplexed_async_connection().await?;
        let count: u64 = conn.incr(&key, 1).await?;
        if count == 1 {
            let _: () = conn.expire(&key, window_secs as i64).await?;
        }
        Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!(error = %err, bucket, "failed to record rate-limit event");
    }
}
