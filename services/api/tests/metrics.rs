//! `/metrics`: closed unless a token is configured, Prometheus text with queue gauges.
mod common;

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::wav;
use talentatalk_api::storage::Secret;

fn get(auth: Option<&str>) -> Request<Body> {
    let mut req = Request::builder().uri("/metrics");
    if let Some(auth) = auth {
        req = req.header("authorization", auth);
    }
    req.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn metrics_requires_token() {
    let Some(ctx) = common::setup().await else { return };
    assert_eq!(
        ctx.raw(get(Some("Bearer anything"))).await.0,
        StatusCode::NOT_FOUND
    );

    let ctx = ctx.with_config(|c| c.metrics_token = Some(Secret("change-me-metrics".into())));
    assert_eq!(ctx.raw(get(None)).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(
        ctx.raw(get(Some("Bearer wrong"))).await.0,
        StatusCode::UNAUTHORIZED
    );

    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let item = ctx.practice_item(&admin, "think", "θɪŋk").await;
    for _ in 0..2 {
        ctx.submit_attempt(&talent, Some(&item), Some(&wav())).await;
    }
    let (status, headers, body) = ctx.raw(get(Some("Bearer change-me-metrics"))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/plain")
    );
    let text = String::from_utf8(body).unwrap();
    assert!(text.contains("# TYPE talentatalk_jobs gauge"), "{text}");
    assert!(
        text.contains("talentatalk_jobs{kind=\"pronunciation.score\",status=\"queued\"} 2"),
        "{text}"
    );
    assert!(text.contains("talentatalk_jobs_oldest_due_seconds "), "{text}");
    assert!(text.contains("talentatalk_build_info{version=\""), "{text}");
    ctx.cleanup().await;
}
