use std::time::Duration;

use axum::{Json, extract::State, http::StatusCode};
use serde::Serialize;
use tonic_health::pb::{
    HealthCheckRequest, health_check_response::ServingStatus, health_client::HealthClient,
};
use utoipa::ToSchema;

use crate::state::AppState;

const CHECK_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Serialize, ToSchema)]
pub struct Health {
    pub status: &'static str,
    pub version: &'static str,
}

#[derive(Serialize, ToSchema)]
pub struct Readiness {
    pub ready: bool,
    pub database: Check,
    pub redis: Check,
    pub ai: Check,
    /// Object storage for recordings.
    pub storage: Check,
}

#[derive(Serialize, ToSchema)]
pub struct Check {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Check {
    /// Logs the detailed cause but only exposes a generic reason (no hosts/ports in responses).
    fn from_result(dependency: &'static str, result: Result<(), String>) -> Self {
        match result {
            Ok(()) => Self {
                ok: true,
                error: None,
            },
            Err(error) => {
                tracing::warn!(dependency, %error, "readiness check failed");
                let reason = if error == "timeout" {
                    "timeout"
                } else {
                    "unavailable"
                };
                Self {
                    ok: false,
                    error: Some(reason.into()),
                }
            }
        }
    }
}

/// Liveness: the process is up. Never touches dependencies.
#[utoipa::path(get, path = "/health", tag = "system", responses((status = 200, body = Health)))]
pub async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
    })
}

/// Readiness: database, Redis, the AI service and object storage are reachable.
#[utoipa::path(
    get,
    path = "/ready",
    tag = "system",
    responses((status = 200, body = Readiness), (status = 503, body = Readiness))
)]
pub async fn ready(State(state): State<AppState>) -> (StatusCode, Json<Readiness>) {
    let (database, redis, ai, storage) = tokio::join!(
        check_db(&state),
        check_redis(&state),
        check_ai(&state),
        check_storage(&state)
    );
    let body = Readiness {
        ready: database.is_ok() && redis.is_ok() && ai.is_ok() && storage.is_ok(),
        database: Check::from_result("database", database),
        redis: Check::from_result("redis", redis),
        ai: Check::from_result("ai", ai),
        storage: Check::from_result("storage", storage),
    };
    let status = if body.ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (status, Json(body))
}

async fn with_timeout<F, T, E>(fut: F) -> Result<T, String>
where
    F: Future<Output = Result<T, E>>,
    E: std::fmt::Display,
{
    match tokio::time::timeout(CHECK_TIMEOUT, fut).await {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("timeout".into()),
    }
}

async fn check_db(state: &AppState) -> Result<(), String> {
    with_timeout(sqlx::query("SELECT 1").execute(&state.db))
        .await
        .map(|_| ())
}

async fn check_redis(state: &AppState) -> Result<(), String> {
    with_timeout(async {
        let mut conn = state.redis.get_multiplexed_async_connection().await?;
        redis::cmd("PING").query_async::<String>(&mut conn).await
    })
    .await
    .map(|_| ())
}

async fn check_ai(state: &AppState) -> Result<(), String> {
    let mut client = HealthClient::new(state.ai.clone());
    let resp = with_timeout(client.check(HealthCheckRequest {
        service: String::new(),
    }))
    .await?;
    if resp.into_inner().status == ServingStatus::Serving as i32 {
        Ok(())
    } else {
        Err("AI service not serving".into())
    }
}

async fn check_storage(state: &AppState) -> Result<(), String> {
    with_timeout(state.store.check()).await
}
