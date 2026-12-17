//! Retention: finished jobs and expired recordings are purged in every organization.
mod common;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use common::{FakeScorer, TestCtx, wav};
use talentatalk_api::{config::RetentionConfig, retention};

async fn age(ctx: &TestCtx, sql: &str) {
    sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(&ctx.owner)
        .await
        .unwrap();
}

#[tokio::test]
async fn purges_old_finished_jobs_only() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Acme").await;
    for (status, days) in [
        ("done", 8),
        ("done", 2),
        ("failed", 31),
        ("dead", 31),
        ("failed", 10),
        ("queued", 100),
        ("running", 100),
    ] {
        sqlx::query(
            "INSERT INTO jobs (organization_id, kind, status, updated_at)
             VALUES ($1, 'x', $2::job_status, now() - make_interval(days => $3))",
        )
        .bind(org)
        .bind(status)
        .bind(days)
        .execute(&ctx.owner)
        .await
        .unwrap();
    }
    let report = retention::purge(&ctx.state, &RetentionConfig::default())
        .await
        .unwrap();
    assert_eq!(report.jobs, 3);
    let left: Vec<String> = sqlx::query_scalar("SELECT status::text FROM jobs ORDER BY status::text")
        .fetch_all(&ctx.owner)
        .await
        .unwrap();
    assert_eq!(left, ["done", "failed", "queued", "running"]);
    ctx.cleanup().await;
}

#[tokio::test]
async fn purges_expired_recordings_in_every_organization() {
    let Some(ctx) = common::setup().await else { return };
    let ctx = ctx.with_scorer(FakeScorer::ok());
    let mut attempts = Vec::new();
    let mut talents = Vec::new();
    for name in ["Org A", "Org B"] {
        let (org, admin) = ctx.org_admin(name).await;
        let talent = ctx
            .talent(org, &format!("t@{}.test", name.replace(' ', "")))
            .await;
        let item = ctx.practice_item(&admin, "think", "θɪŋk").await;
        for _ in 0..2 {
            let (status, body) = ctx.submit_attempt(&talent, Some(&item), Some(&wav())).await;
            assert_eq!(status, StatusCode::ACCEPTED);
            attempts.push(body["id"].as_str().unwrap().to_owned());
        }
        talents.push(talent);
    }
    ctx.drain_jobs().await;
    // A finished but young recording, and an old one still waiting for its score.
    let (status, body) = ctx
        .submit_attempt(&talents[0], Some(&ctx_item(&ctx).await), Some(&wav()))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let pending = body["id"].as_str().unwrap().to_owned();
    age(
        &ctx,
        &format!(
            "UPDATE pronunciation_audio SET created_at = now() - interval '91 days'
             WHERE attempt_id IN ('{}', '{}', '{pending}')",
            attempts[0], attempts[2]
        ),
    )
    .await;
    assert_eq!(ctx.store.keys().len(), 5);

    let report = retention::purge(&ctx.state, &RetentionConfig::default())
        .await
        .unwrap();
    assert_eq!(report.recordings, 2);
    let left: Vec<String> = sqlx::query_scalar("SELECT attempt_id::text FROM pronunciation_audio ORDER BY 1")
        .fetch_all(&ctx.owner)
        .await
        .unwrap();
    let mut expected = vec![attempts[1].clone(), attempts[3].clone(), pending.clone()];
    expected.sort();
    assert_eq!(left, expected);
    assert_eq!(ctx.store.keys().len(), 3, "objects go with their rows");
    assert!(
        ctx.store
            .keys()
            .iter()
            .all(|k| !k.contains(&attempts[0]) && !k.contains(&attempts[2]))
    );

    // The attempt keeps its score; only the recording is gone.
    let (status, body) = ctx
        .call(
            Method::GET,
            &format!("/v1/pronunciation/attempts/{}", attempts[0]),
            &talents[0],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["score"], 75.0);
    let req = Request::builder()
        .uri(format!("/v1/pronunciation/attempts/{}/audio", attempts[0]))
        .header("authorization", &talents[0])
        .body(Body::empty())
        .unwrap();
    assert_eq!(ctx.raw(req).await.0, StatusCode::NOT_FOUND);
    ctx.cleanup().await;
}

/// Any item visible to the first talent (a global one created by a platform admin).
async fn ctx_item(ctx: &TestCtx) -> String {
    let (_, platform) = ctx.platform_admin().await;
    ctx.practice_item(&platform, "this", "ðɪs").await
}

#[tokio::test]
async fn purges_expired_conversation_audio_and_can_be_disabled() {
    let Some(ctx) = common::setup().await else { return };
    let ai = common::FakeConversationAi::new();
    let ctx = ctx.with_conversation_ai(ai);
    let (org, admin) = ctx.org_admin("Org A").await;
    let talent = ctx.talent(org, "t@a.test").await;
    let topic = ctx.topic(&admin, "Remote work", "intermediate").await;
    let (status, body) = ctx
        .call(
            Method::POST,
            "/v1/conversations",
            &talent,
            Some(serde_json::json!({"kind": "conversation", "topic_id": topic})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let session = body["id"].as_str().unwrap().to_owned();
    let (status, _) = ctx.send_turn(&talent, &session, None, Some(&wav())).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    ctx.drain_jobs().await;
    age(
        &ctx,
        "UPDATE conversation_audio SET created_at = now() - interval '91 days'",
    )
    .await;

    let keep_all = RetentionConfig {
        audio_days: 0,
        ..RetentionConfig::default()
    };
    assert_eq!(
        retention::purge(&ctx.state, &keep_all).await.unwrap().recordings,
        0
    );
    assert_eq!(ctx.count("SELECT count(*) FROM conversation_audio").await, 1);

    let report = retention::purge(&ctx.state, &RetentionConfig::default())
        .await
        .unwrap();
    assert_eq!(report.recordings, 1);
    assert_eq!(ctx.count("SELECT count(*) FROM conversation_audio").await, 0);
    assert!(ctx.store.keys().is_empty());
    // The transcript stays.
    assert_eq!(
        ctx.count("SELECT count(*) FROM conversation_turns WHERE role = 'user' AND text <> ''")
            .await,
        1
    );
    ctx.cleanup().await;
}

#[tokio::test]
async fn store_outage_keeps_rows() {
    let Some(ctx) = common::setup().await else { return };
    let ctx = ctx.with_scorer(FakeScorer::ok());
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let item = ctx.practice_item(&admin, "think", "θɪŋk").await;
    ctx.submit_attempt(&talent, Some(&item), Some(&wav())).await;
    ctx.drain_jobs().await;
    age(
        &ctx,
        "UPDATE pronunciation_audio SET created_at = now() - interval '91 days'",
    )
    .await;
    ctx.store.set_failing(true);
    assert!(
        retention::purge(&ctx.state, &RetentionConfig::default())
            .await
            .is_err()
    );
    ctx.store.set_failing(false);
    assert_eq!(ctx.count("SELECT count(*) FROM pronunciation_audio").await, 1);
    assert_eq!(ctx.store.keys().len(), 1);
    ctx.cleanup().await;
}
