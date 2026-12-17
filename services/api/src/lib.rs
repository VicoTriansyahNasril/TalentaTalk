pub mod ai;
pub mod assessment;
pub mod audio;
pub mod auth;
pub mod catalog;
pub mod config;
pub mod conversation;
pub mod db;
pub mod error;
pub mod jobs;
pub mod materials;
pub mod openapi;
pub mod orgs;
pub mod pagination;
pub mod practice;
pub mod progress;
pub mod realtime;
pub mod retention;
pub mod routes;
pub mod scoring;
pub mod sheet;
pub mod state;
pub mod storage;
pub mod talents;
pub mod users;
pub mod validate;

use std::time::Duration;

use axum::{
    Json, Router,
    http::{HeaderName, HeaderValue, Method, StatusCode, header},
    routing::get,
};
use tower_http::{
    cors::{AllowOrigin, CorsLayer},
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    timeout::TimeoutLayer,
    trace::TraceLayer,
};
use utoipa::OpenApi;

use crate::{config::Config, state::AppState};

const REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

pub fn router(state: AppState, config: &Config) -> Router {
    let origins: Vec<HeaderValue> = config
        .cors_origins
        .iter()
        .filter_map(|o| o.parse().ok())
        .collect();

    let v1 = Router::new()
        .route(
            "/openapi.json",
            get(|| async { Json(openapi::ApiDoc::openapi()) }),
        )
        .merge(auth::routes::router())
        .merge(orgs::router())
        .merge(talents::router())
        .merge(materials::router())
        .merge(catalog::router())
        .merge(practice::router())
        .merge(assessment::router())
        .merge(conversation::router())
        .merge(progress::router())
        .route("/ws", get(realtime::ws::upgrade));

    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            HeaderName::from_static("x-client"),
        ])
        .expose_headers([header::RETRY_AFTER, header::CONTENT_DISPOSITION]);

    Router::new()
        .route("/health", get(routes::health::health))
        .route("/ready", get(routes::health::ready))
        .route("/metrics", get(routes::metrics::metrics))
        .nest("/v1", v1)
        .with_state(state)
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(30),
        ))
        .layer(cors)
        .layer(PropagateRequestIdLayer::new(REQUEST_ID))
        .layer(TraceLayer::new_for_http())
        .layer(SetRequestIdLayer::new(REQUEST_ID, MakeRequestUuid))
}
