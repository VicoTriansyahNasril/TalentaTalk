//! Placement pre-test: status, set selection, level from the score, skip and retake.
mod common;

use axum::http::{Method, StatusCode};
use common::{FakeScorer, TestCtx, perfect_result, wav};
use serde_json::{Value, json};

const ITEMS: &[(&str, &str)] = &[("I think so.", "aɪ θɪŋk soʊ"), ("Thank you.", "θæŋk ju")];

async fn status(ctx: &TestCtx, auth: &str) -> Value {
    let (code, body) = ctx.call(Method::GET, "/v1/placement", auth, None).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    body
}

async fn start(ctx: &TestCtx, auth: &str) -> (StatusCode, Value) {
    ctx.call(Method::POST, "/v1/placement/start", auth, None).await
}

/// Answers every position, finishes and runs the scorer; returns the final session.
async fn take(ctx: &TestCtx, auth: &str) -> Value {
    let (code, session) = start(ctx, auth).await;
    assert!(code.is_success(), "{session}");
    let id = session["id"].as_str().unwrap().to_owned();
    for position in 1..=session["item_count"].as_i64().unwrap() as i32 {
        let (code, body) = ctx.answer(auth, &id, position, Some(&wav())).await;
        assert_eq!(code, StatusCode::ACCEPTED, "{body}");
    }
    ctx.call(
        Method::POST,
        &format!("/v1/exam-sessions/{id}/finish"),
        auth,
        None,
    )
    .await;
    ctx.drain_jobs().await;
    ctx.call(Method::GET, &format!("/v1/exam-sessions/{id}"), auth, None)
        .await
        .1
}

#[tokio::test]
async fn status_is_none_until_taken() {
    let Some(ctx) = common::setup().await else { return };
    let ctx = ctx.with_scorer(FakeScorer::ok());
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;

    let body = status(&ctx, &talent).await;
    assert_eq!(body["status"], "none");
    assert_eq!(body["available"], false);
    assert!(body["level"].is_null() && body["pending_session_id"].is_null());

    ctx.exam_set(&admin, "Pre-Test", "Pre-test Acme", ITEMS).await;
    assert_eq!(status(&ctx, &talent).await["available"], true);

    let (code, session) = start(&ctx, &talent).await;
    assert_eq!(code, StatusCode::CREATED, "{session}");
    assert_eq!(session["purpose"], "placement");
    let body = status(&ctx, &talent).await;
    assert_eq!(body["status"], "none");
    assert_eq!(body["pending_session_id"], session["id"]);
    // Starting again resumes.
    let (code, again) = start(&ctx, &talent).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(again["id"], session["id"]);

    let (_, root) = ctx.platform_admin().await;
    let (code, _) = ctx.call(Method::GET, "/v1/placement", &root, None).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    ctx.cleanup().await;
}

#[tokio::test]
async fn start_prefers_org_set_over_global() {
    let Some(ctx) = common::setup().await else { return };
    let (org, admin) = ctx.org_admin("Acme").await;
    let (_, root) = ctx.platform_admin().await;
    let talent = ctx.talent(org, "t@acme.test").await;

    ctx.exam_set(&root, "placement", "Global pre-test", ITEMS).await;
    // A regular set and an inactive org placement set are ignored.
    ctx.exam_set(&admin, "Umum", "Biasa", ITEMS).await;
    let inactive = ctx.exam_set(&admin, "placement", "Nonaktif", ITEMS).await;
    ctx.call(
        Method::PATCH,
        &format!("/v1/exam-sets/{inactive}"),
        &admin,
        Some(json!({"active": false})),
    )
    .await;
    let (code, session) = start(&ctx, &talent).await;
    assert_eq!(code, StatusCode::CREATED);
    assert_eq!(session["title"], "Global pre-test");
    ctx.call(
        Method::POST,
        &format!("/v1/exam-sessions/{}/finish", session["id"].as_str().unwrap()),
        &talent,
        None,
    )
    .await;

    ctx.exam_set(&admin, "PRETEST", "Pre-test Acme", ITEMS).await;
    let (_, session) = start(&ctx, &talent).await;
    assert_eq!(session["title"], "Pre-test Acme");
    ctx.cleanup().await;
}

#[tokio::test]
async fn start_without_placement_set_is_404() {
    let Some(ctx) = common::setup().await else { return };
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    ctx.exam_set(&admin, "Umum", "Biasa", ITEMS).await;
    ctx.exam_set(&admin, "placement", "Kosong", &[]).await;
    let (code, body) = start(&ctx, &talent).await;
    assert_eq!(code, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["detail"], "Pre-test belum tersedia");
    ctx.cleanup().await;
}

#[tokio::test]
async fn completed_placement_sets_level() {
    let Some(ctx) = common::setup().await else { return };
    let ctx = ctx.with_scorer(FakeScorer::ok()); // every answer scores 75
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    ctx.exam_set(&admin, "placement", "Pre-test", ITEMS).await;

    let session = take(&ctx, &talent).await;
    assert_eq!(session["status"], "completed", "{session}");
    assert_eq!(session["score"], 75.0);
    assert_eq!(session["level"], "advanced");
    assert_eq!(session["result"]["level"], "advanced");

    let body = status(&ctx, &talent).await;
    assert_eq!(body["status"], "completed");
    assert_eq!(body["level"], "advanced");
    assert_eq!(body["score"], 75.0);
    assert_eq!(body["session_id"], session["id"]);
    assert!(body["taken_at"].is_string());
    assert!(body["pending_session_id"].is_null());

    let (_, page) = ctx
        .call(Method::GET, "/v1/exam-sessions?purpose=placement", &talent, None)
        .await;
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    ctx.cleanup().await;
}

#[tokio::test]
async fn skip_records_beginner_and_is_rejected_after_completion() {
    let Some(ctx) = common::setup().await else { return };
    let ctx = ctx.with_scorer(FakeScorer::ok());
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;

    let (code, body) = ctx.call(Method::POST, "/v1/placement/skip", &talent, None).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "skipped");
    assert_eq!(body["level"], "beginner");
    assert!(body["score"].is_null());
    // Idempotent.
    let (code, _) = ctx.call(Method::POST, "/v1/placement/skip", &talent, None).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(ctx.count("SELECT count(*) FROM placement_tests").await, 1);

    // A skipped talent may still take the pre-test later; afterwards skipping is a conflict.
    ctx.exam_set(&admin, "placement", "Pre-test", ITEMS).await;
    take(&ctx, &talent).await;
    assert_eq!(status(&ctx, &talent).await["status"], "completed");
    let (code, body) = ctx.call(Method::POST, "/v1/placement/skip", &talent, None).await;
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
    ctx.cleanup().await;
}

#[tokio::test]
async fn retake_uses_newest_result() {
    let Some(ctx) = common::setup().await else { return };
    let scorer = FakeScorer::ok();
    let ctx = ctx.with_scorer(scorer.clone());
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    ctx.exam_set(&admin, "placement", "Pre-test", ITEMS).await;

    take(&ctx, &talent).await;
    assert_eq!(status(&ctx, &talent).await["level"], "advanced");

    let mut low = perfect_result();
    low.score = 40.0;
    scorer.set(Ok(low));
    let second = take(&ctx, &talent).await;
    assert_eq!(second["level"], "beginner");
    let body = status(&ctx, &talent).await;
    assert_eq!(body["level"], "beginner");
    assert_eq!(body["score"], 40.0);
    assert_eq!(body["session_id"], second["id"]);
    ctx.cleanup().await;
}

#[tokio::test]
async fn unscorable_placement_records_no_level() {
    let Some(ctx) = common::setup().await else { return };
    let scorer = FakeScorer::with(
        Err(talentatalk_api::scoring::ScoreError::Rejected("bad".into())),
        std::time::Duration::ZERO,
    );
    let ctx = ctx.with_scorer(scorer);
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    ctx.exam_set(&admin, "placement", "Pre-test", ITEMS).await;
    let session = take(&ctx, &talent).await;
    assert_eq!(session["status"], "completed");
    assert!(session["score"].is_null() && session["level"].is_null());
    let body = status(&ctx, &talent).await;
    assert_eq!(body["status"], "none");
    assert_eq!(ctx.count("SELECT count(*) FROM placement_tests").await, 0);
    ctx.cleanup().await;
}
