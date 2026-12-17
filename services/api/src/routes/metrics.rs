//! Prometheus text metrics (`GET /metrics`). Off unless `METRICS_TOKEN` is set; then the
//! scraper must send `Authorization: Bearer <token>`.

use std::fmt::Write;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};

use crate::{error::ApiError, state::AppState};

/// Queue gauges for monitoring (Prometheus text format).
#[utoipa::path(
    get, path = "/metrics", tag = "system", operation_id = "metrics",
    security(("bearer" = [])),
    responses(
        (status = 200, content_type = "text/plain", body = String),
        (status = 401, description = "Token salah atau tidak ada"),
        (status = 404, description = "Metrics tidak diaktifkan"),
    )
)]
pub async fn metrics(State(state): State<AppState>, headers: HeaderMap) -> Result<Response, ApiError> {
    let Some(token) = &state.config.metrics_token else {
        return Err(ApiError::NotFound);
    };
    let given = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("");
    // Compare digests so the comparison time does not depend on the token's prefix.
    if Sha256::digest(given.as_bytes()) != Sha256::digest(token.0.as_bytes()) {
        return Err(ApiError::Unauthorized);
    }

    let rows: Vec<(String, String, i64, f64)> =
        sqlx::query_as("SELECT kind, status, jobs, oldest_due_seconds FROM job_stats()")
            .fetch_all(&state.db)
            .await?;
    let mut out = String::new();
    let _ = writeln!(out, "# HELP talentatalk_build_info Build information.");
    let _ = writeln!(out, "# TYPE talentatalk_build_info gauge");
    let _ = writeln!(
        out,
        "talentatalk_build_info{{version=\"{}\"}} 1",
        env!("CARGO_PKG_VERSION")
    );
    let _ = writeln!(
        out,
        "# HELP talentatalk_jobs Jobs in the queue table by kind and status."
    );
    let _ = writeln!(out, "# TYPE talentatalk_jobs gauge");
    for (kind, status, jobs, _) in &rows {
        let _ = writeln!(
            out,
            "talentatalk_jobs{{kind=\"{}\",status=\"{}\"}} {jobs}",
            escape(kind),
            escape(status)
        );
    }
    let oldest = rows.iter().map(|r| r.3).fold(0.0_f64, f64::max);
    let _ = writeln!(
        out,
        "# HELP talentatalk_jobs_oldest_due_seconds Age of the oldest queued job that is due."
    );
    let _ = writeln!(out, "# TYPE talentatalk_jobs_oldest_due_seconds gauge");
    let _ = writeln!(out, "talentatalk_jobs_oldest_due_seconds {oldest:.3}");
    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/plain; version=0.0.4; charset=utf-8")],
        out,
    )
        .into_response())
}

fn escape(label: &str) -> String {
    label
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}
