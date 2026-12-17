//! Scoring job runner: results, retries, AI outages, concurrency and lease recovery.
mod common;

use std::{sync::Arc, time::Duration};

use axum::http::{Method, StatusCode};
use common::{FakeScorer, TestCtx, perfect_result, wav};
use serde_json::Value;
use talentatalk_api::{jobs, scoring::ScoreError};

/// Context with `scorer`, an org, a talent and one item; returns (ctx, talent auth, item id).
async fn setup(scorer: Arc<FakeScorer>) -> Option<(TestCtx, String, String)> {
    let ctx = common::setup().await?.with_scorer(scorer);
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let item = ctx.practice_item(&admin, "think", "θɪŋk").await;
    Some((ctx, talent, item))
}

async fn submit(ctx: &TestCtx, talent: &str, item: &str) -> String {
    let (status, body) = ctx.submit_attempt(talent, Some(item), Some(&wav())).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    body["id"].as_str().unwrap().to_owned()
}

async fn attempt(ctx: &TestCtx, talent: &str, id: &str) -> Value {
    let (status, body) = ctx
        .call(
            Method::GET,
            &format!("/v1/pronunciation/attempts/{id}"),
            talent,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

async fn job_row(ctx: &TestCtx) -> (String, i32, Option<String>) {
    sqlx::query_as("SELECT status::text, attempts, last_error FROM jobs")
        .fetch_one(&ctx.owner)
        .await
        .unwrap()
}

/// Makes every queued job due now.
async fn make_due(ctx: &TestCtx) {
    sqlx::query("UPDATE jobs SET run_after = now() WHERE status = 'queued'")
        .execute(&ctx.owner)
        .await
        .unwrap();
}

#[tokio::test]
async fn runner_scores_attempt() {
    let scorer = FakeScorer::ok();
    let Some((ctx, talent, item)) = setup(scorer.clone()).await else {
        return;
    };
    let id = submit(&ctx, &talent, &item).await;

    assert_eq!(jobs::run_once(&ctx.state, 10).await.unwrap(), 1);
    let body = attempt(&ctx, &talent, &id).await;
    assert_eq!(body["status"], "done", "{body}");
    assert_eq!(body["score"], 75.0);
    assert_eq!(body["model_version"], "fake-1");
    assert_eq!(body["spoken_ipa"], "s ɪ ŋ k");
    assert_eq!(body["phonemes"][0]["expected"], "θ");
    assert_eq!(body["phonemes"][0]["status"], "substituted");
    assert_eq!(body["phonemes"].as_array().unwrap().len(), 4);
    assert!(body["scored_at"].is_string());
    assert_eq!(job_row(&ctx).await.0, "done");

    let input = scorer.last.lock().unwrap().clone().unwrap();
    assert_eq!(input.target_ipa, "θɪŋk");
    assert_eq!(input.target_text, "think");
    assert_eq!(input.mime_type, "audio/wav");
    assert_eq!(input.audio, wav());
    assert_eq!(jobs::run_once(&ctx.state, 10).await.unwrap(), 0, "nothing left");
    ctx.cleanup().await;
}

#[tokio::test]
async fn ai_unavailable_keeps_attempt_queued() {
    let scorer = FakeScorer::with(Err(ScoreError::Unavailable("down".into())), Duration::ZERO);
    let Some((ctx, talent, item)) = setup(scorer.clone()).await else {
        return;
    };
    let id = submit(&ctx, &talent, &item).await;

    for _ in 0..3 {
        make_due(&ctx).await;
        assert_eq!(jobs::run_once(&ctx.state, 10).await.unwrap(), 1);
        assert_eq!(attempt(&ctx, &talent, &id).await["status"], "queued");
        let (status, attempts, error) = job_row(&ctx).await;
        assert_eq!(
            (status.as_str(), attempts),
            ("queued", 0),
            "outage must not consume retries"
        );
        assert!(error.unwrap().contains("unavailable"));
    }
    // Not due yet: backoff holds it back.
    assert_eq!(jobs::run_once(&ctx.state, 10).await.unwrap(), 0);

    // The AI comes back.
    scorer.set(Ok(perfect_result()));
    make_due(&ctx).await;
    jobs::run_once(&ctx.state, 10).await.unwrap();
    assert_eq!(attempt(&ctx, &talent, &id).await["status"], "done");

    // A job older than the outage window fails with ai_unavailable.
    scorer.set(Err(ScoreError::Unavailable("down".into())));
    let old = submit(&ctx, &talent, &item).await;
    sqlx::query("UPDATE jobs SET created_at = now() - interval '31 minutes' WHERE status = 'queued'")
        .execute(&ctx.owner)
        .await
        .unwrap();
    jobs::run_once(&ctx.state, 10).await.unwrap();
    let body = attempt(&ctx, &talent, &old).await;
    assert_eq!(body["status"], "failed");
    assert_eq!(body["error_code"], "ai_unavailable");
    ctx.cleanup().await;
}

#[tokio::test]
async fn rejected_audio_fails_attempt() {
    let scorer = FakeScorer::with(Err(ScoreError::Rejected("bad audio".into())), Duration::ZERO);
    let Some((ctx, talent, item)) = setup(scorer).await else {
        return;
    };
    let id = submit(&ctx, &talent, &item).await;
    jobs::run_once(&ctx.state, 10).await.unwrap();
    let body = attempt(&ctx, &talent, &id).await;
    assert_eq!(body["status"], "failed");
    assert_eq!(body["error_code"], "audio_invalid");
    assert_eq!(job_row(&ctx).await.0, "failed");
    ctx.cleanup().await;
}

#[tokio::test]
async fn transient_errors_exhaust_to_failed() {
    let scorer = FakeScorer::with(Err(ScoreError::Transient("boom".into())), Duration::ZERO);
    let Some((ctx, talent, item)) = setup(scorer.clone()).await else {
        return;
    };
    let id = submit(&ctx, &talent, &item).await;
    for round in 1..=5 {
        make_due(&ctx).await;
        assert_eq!(jobs::run_once(&ctx.state, 10).await.unwrap(), 1, "round {round}");
    }
    let body = attempt(&ctx, &talent, &id).await;
    assert_eq!(body["status"], "failed");
    assert_eq!(body["error_code"], "scoring_failed");
    assert_eq!(
        job_row(&ctx).await,
        ("failed".into(), 5, Some("scoring failed: boom".into()))
    );
    assert_eq!(scorer.calls(), 5);
    ctx.cleanup().await;
}

#[tokio::test]
async fn concurrent_runners_process_each_job_once() {
    let scorer = FakeScorer::with(Ok(perfect_result()), Duration::from_millis(50));
    let Some((ctx, talent, item)) = setup(scorer.clone()).await else {
        return;
    };
    let mut ids = Vec::new();
    for _ in 0..8 {
        ids.push(submit(&ctx, &talent, &item).await);
    }
    let (a, b, c) = tokio::join!(
        jobs::run_once(&ctx.state, 3),
        jobs::run_once(&ctx.state, 3),
        jobs::run_once(&ctx.state, 3),
    );
    let mut claimed = a.unwrap() + b.unwrap() + c.unwrap();
    while claimed < 8 {
        let n = jobs::run_once(&ctx.state, 3).await.unwrap();
        assert!(n > 0, "jobs left unclaimed");
        claimed += n;
    }
    assert_eq!(claimed, 8);
    assert_eq!(scorer.calls(), 8, "a job was scored twice");
    for id in &ids {
        assert_eq!(attempt(&ctx, &talent, id).await["status"], "done");
    }
    ctx.cleanup().await;
}

#[tokio::test]
async fn expired_lease_is_reclaimed() {
    let scorer = FakeScorer::ok();
    let Some((ctx, talent, item)) = setup(scorer.clone()).await else {
        return;
    };
    let id = submit(&ctx, &talent, &item).await;
    // A runner claimed it and crashed (status running, attempt processing).
    sqlx::query("SELECT * FROM claim_jobs(1, 60)")
        .execute(&ctx.app)
        .await
        .unwrap();
    sqlx::query("UPDATE pronunciation_attempts SET status = 'processing'")
        .execute(&ctx.owner)
        .await
        .unwrap();
    assert_eq!(
        jobs::run_once(&ctx.state, 10).await.unwrap(),
        0,
        "lease still held"
    );

    sqlx::query("UPDATE jobs SET locked_until = now() - interval '1 second'")
        .execute(&ctx.owner)
        .await
        .unwrap();
    assert_eq!(jobs::run_once(&ctx.state, 10).await.unwrap(), 1);
    assert_eq!(attempt(&ctx, &talent, &id).await["status"], "done");
    assert_eq!(job_row(&ctx).await.1, 2);
    ctx.cleanup().await;
}

#[tokio::test]
async fn finished_attempt_job_is_idempotent() {
    let scorer = FakeScorer::ok();
    let Some((ctx, talent, item)) = setup(scorer.clone()).await else {
        return;
    };
    let id = submit(&ctx, &talent, &item).await;
    jobs::run_once(&ctx.state, 10).await.unwrap();
    // Re-deliver the same job (at-least-once).
    sqlx::query("UPDATE jobs SET status = 'queued'")
        .execute(&ctx.owner)
        .await
        .unwrap();
    assert_eq!(jobs::run_once(&ctx.state, 10).await.unwrap(), 1);
    assert_eq!(scorer.calls(), 1, "finished attempts are not scored again");
    assert_eq!(attempt(&ctx, &talent, &id).await["score"], 75.0);
    assert_eq!(job_row(&ctx).await.0, "done");
    ctx.cleanup().await;
}

#[tokio::test]
async fn spawned_runner_is_woken_by_submissions() {
    let scorer = FakeScorer::ok();
    let Some((ctx, talent, item)) = setup(scorer).await else {
        return;
    };
    let runner = jobs::spawn(ctx.state.clone(), 2);
    let id = submit(&ctx, &talent, &item).await;
    let mut status = Value::Null;
    for _ in 0..50 {
        status = attempt(&ctx, &talent, &id).await["status"].clone();
        if status == "done" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    runner.abort();
    assert_eq!(status, "done");
    ctx.cleanup().await;
}
