use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use talentatalk_api::{config::Config, router, state::AppState};
use tower::ServiceExt;

fn test_config() -> Config {
    let keys = talentatalk_api::auth::jwt::generate_pem_pair().unwrap();
    Config {
        addr: "127.0.0.1:0".parse().unwrap(),
        database_url: "postgres://nobody:nothing@127.0.0.1:1/none".into(),
        redis_url: "redis://127.0.0.1:1".into(),
        ai_grpc_url: "http://127.0.0.1:1".into(),
        cors_origins: vec!["http://localhost:5174".into()],
        migrate_on_start: false,
        migration_database_url: None,
        jwt_private_key_pem: keys.0,
        jwt_public_key_pem: keys.1,
        cookie_secure: true,
        trust_proxy: false,
        redis_namespace: "tt".into(),
        job_runner_enabled: false,
        job_concurrency: 1,
        retention: Default::default(),
        metrics_token: None,
        storage: talentatalk_api::storage::StorageConfig {
            endpoint: "http://127.0.0.1:1".into(),
            ..Default::default()
        },
    }
}

#[tokio::test]
async fn health_is_ok_without_dependencies() {
    let config = test_config();
    let app = router(AppState::lazy(&config).unwrap(), &config);
    let res = app
        .oneshot(Request::get("/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert!(res.headers().contains_key("x-request-id"));
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "ok");
}

#[tokio::test]
async fn ready_reports_unavailable_dependencies() {
    let config = test_config();
    let app = router(AppState::lazy(&config).unwrap(), &config);
    let res = app
        .oneshot(Request::get("/ready").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), 503);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["ready"], false);
    assert_eq!(json["database"]["ok"], false);
    // Internal hosts/ports must not leak into the public response.
    for dep in ["database", "redis", "ai", "storage"] {
        let reason = json[dep]["error"].as_str().unwrap();
        assert!(matches!(reason, "unavailable" | "timeout"), "{dep}: {reason}");
    }
}

#[tokio::test]
async fn responses_carry_security_headers() {
    let config = test_config();
    let app = router(AppState::lazy(&config).unwrap(), &config);
    let res = app
        .oneshot(Request::get("/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let h = res.headers();
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert_eq!(h["x-frame-options"], "DENY");
    assert_eq!(h["referrer-policy"], "no-referrer");
    assert_eq!(h["cache-control"], "no-store");
}

#[test]
fn config_debug_hides_secrets() {
    let mut config = test_config();
    config.database_url = "postgres://app:db-password-value@db/x".into();
    config.migration_database_url = Some("postgres://owner:owner-password-value@db/x".into());
    config.redis_url = "redis://:redis-password-value@cache:6379".into();
    config.storage.secret_key = talentatalk_api::storage::Secret("s3-secret-value".into());
    config.metrics_token = Some(talentatalk_api::storage::Secret("metrics-token-value".into()));
    let debug = format!("{config:?}");
    for secret in [
        "db-password-value",
        "owner-password-value",
        "redis-password-value",
        "s3-secret-value",
        "metrics-token-value",
        "PRIVATE KEY",
    ] {
        assert!(!debug.contains(secret), "{secret} leaked: {debug}");
    }
    assert!(debug.contains("db/x"), "non-secret parts stay readable: {debug}");
}
