//! Exam sessions: start/resume, answers through the scoring pipeline, finish, results, history.
mod common;

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use common::{FakeScorer, TestCtx, wav};
use serde_json::{Value, json};
use talentatalk_api::scoring::ScoreError;

const ITEMS: &[(&str, &str)] = &[
    ("I think so.", "aɪ θɪŋk soʊ"),
    ("Thank you very much.", "θæŋk ju ˈvɛri mʌtʃ"),
    ("See you tomorrow.", "si ju təˈmɑroʊ"),
];

struct Fixture {
    ctx: TestCtx,
    scorer: Arc<FakeScorer>,
    admin: String,
    talent: String,
    set: String,
}

async fn fixture() -> Option<Fixture> {
    let scorer = FakeScorer::ok();
    let ctx = common::setup().await?.with_scorer(scorer.clone());
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let set = ctx.exam_set(&admin, "Umum", "Ujian 1", ITEMS).await;
    Some(Fixture {
        ctx,
        scorer,
        admin,
        talent,
        set,
    })
}

async fn start(ctx: &TestCtx, auth: &str, set: &str) -> (StatusCode, Value) {
    ctx.call(
        Method::POST,
        "/v1/exam-sessions",
        auth,
        Some(json!({ "exam_set_id": set })),
    )
    .await
}

async fn get(ctx: &TestCtx, auth: &str, id: &str) -> Value {
    let (status, body) = ctx
        .call(Method::GET, &format!("/v1/exam-sessions/{id}"), auth, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

async fn finish(ctx: &TestCtx, auth: &str, id: &str) -> (StatusCode, Value) {
    ctx.call(
        Method::POST,
        &format!("/v1/exam-sessions/{id}/finish"),
        auth,
        None,
    )
    .await
}

fn id(body: &Value) -> String {
    body["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn start_snapshots_items_and_resumes() {
    let Some(f) = fixture().await else { return };
    let (status, body) = start(&f.ctx, &f.talent, &f.set).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["status"], "in_progress");
    assert_eq!(body["purpose"], "exam");
    assert_eq!(body["title"], "Ujian 1");
    assert_eq!(body["category"], "Umum");
    assert_eq!(body["item_count"], 3);
    assert_eq!(body["answered_count"], 0);
    assert!(body["result"].is_null());
    let answers = body["answers"].as_array().unwrap();
    assert_eq!(answers.len(), 3);
    assert_eq!(answers[1]["position"], 2);
    assert_eq!(answers[1]["sentence"], "Thank you very much.");
    assert_eq!(answers[1]["ipa"], "θæŋk ju ˈvɛri mʌtʃ");
    assert_eq!(answers[1]["outcome"], "unanswered");
    assert!(answers[1]["attempt"].is_null());

    // Starting again resumes the same session.
    let (status, again) = start(&f.ctx, &f.talent, &f.set).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["id"], body["id"]);
    assert_eq!(f.ctx.count("SELECT count(*) FROM exam_sessions").await, 1);

    // After finishing, a new session starts.
    finish(&f.ctx, &f.talent, &id(&body)).await;
    let (status, third) = start(&f.ctx, &f.talent, &f.set).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_ne!(third["id"], body["id"]);
    f.ctx.cleanup().await;
}

#[tokio::test]
async fn inactive_empty_or_foreign_set_is_not_found() {
    let Some(f) = fixture().await else { return };
    let empty = f.ctx.exam_set(&f.admin, "Umum", "Kosong", &[]).await;
    let inactive = f.ctx.exam_set(&f.admin, "Umum", "Nonaktif", ITEMS).await;
    let (status, _) = f
        .ctx
        .call(
            Method::PATCH,
            &format!("/v1/exam-sets/{inactive}"),
            &f.admin,
            Some(json!({"active": false})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, other_admin) = f.ctx.org_admin("Other").await;
    let foreign = f.ctx.exam_set(&other_admin, "Umum", "Asing", ITEMS).await;
    let unknown = uuid::Uuid::now_v7().to_string();
    for set in [empty, inactive, foreign, unknown] {
        let (status, body) = start(&f.ctx, &f.talent, &set).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    }
    assert_eq!(f.ctx.count("SELECT count(*) FROM exam_sessions").await, 0);
    f.ctx.cleanup().await;
}

#[tokio::test]
async fn platform_admin_cannot_take_exams() {
    let Some(f) = fixture().await else { return };
    let (_, root) = f.ctx.platform_admin().await;
    let (status, _) = start(&f.ctx, &root, &f.set).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = f.ctx.call(Method::GET, "/v1/exam-sessions", &root, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // An org admin may take exams like a talent.
    let (status, _) = start(&f.ctx, &f.admin, &f.set).await;
    assert_eq!(status, StatusCode::CREATED);
    f.ctx.cleanup().await;
}

#[tokio::test]
async fn answer_queues_attempt_and_links_it() {
    let Some(f) = fixture().await else { return };
    let (_, session) = start(&f.ctx, &f.talent, &f.set).await;
    let sid = id(&session);

    let (status, attempt) = f.ctx.answer(&f.talent, &sid, 2, Some(&wav())).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{attempt}");
    assert_eq!(attempt["status"], "queued");
    assert_eq!(attempt["kind"], "sentence");
    assert!(attempt["item_id"].is_null());
    assert_eq!(attempt["target_text"], "Thank you very much.");
    assert_eq!(attempt["target_ipa"], "θæŋk ju ˈvɛri mʌtʃ");
    let origin: String = sqlx::query_scalar("SELECT origin FROM pronunciation_attempts")
        .fetch_one(&f.ctx.owner)
        .await
        .unwrap();
    assert_eq!(origin, "exam");

    let body = get(&f.ctx, &f.talent, &sid).await;
    assert_eq!(body["answered_count"], 1);
    assert_eq!(body["answers"][1]["outcome"], "pending");
    assert_eq!(body["answers"][1]["attempt"]["id"], attempt["id"]);

    // The attempt is scored by the M3 runner and readable through the attempts endpoint.
    assert_eq!(f.ctx.drain_jobs().await, 1);
    let body = get(&f.ctx, &f.talent, &sid).await;
    assert_eq!(body["answers"][1]["outcome"], "scored");
    assert_eq!(body["answers"][1]["attempt"]["score"], 75.0);
    let (status, _) = f
        .ctx
        .call(
            Method::GET,
            &format!("/v1/pronunciation/attempts/{}", attempt["id"].as_str().unwrap()),
            &f.talent,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Re-recording replaces the answer's attempt.
    let (status, again) = f.ctx.answer(&f.talent, &sid, 2, Some(&wav())).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let body = get(&f.ctx, &f.talent, &sid).await;
    assert_eq!(body["answers"][1]["attempt"]["id"], again["id"]);
    assert_eq!(body["answered_count"], 1);
    f.ctx.cleanup().await;
}

#[tokio::test]
async fn answer_validates_position_audio_and_status() {
    let Some(f) = fixture().await else { return };
    let (_, session) = start(&f.ctx, &f.talent, &f.set).await;
    let sid = id(&session);

    let (status, body) = f.ctx.answer(&f.talent, &sid, 1, Some(b"not a wav")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["errors"][0]["field"], "audio");
    let (status, body) = f.ctx.answer(&f.talent, &sid, 1, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    for position in [0, 4] {
        let (status, _) = f.ctx.answer(&f.talent, &sid, position, Some(&wav())).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let unknown = uuid::Uuid::now_v7().to_string();
    let (status, _) = f.ctx.answer(&f.talent, &unknown, 1, Some(&wav())).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        f.ctx.count("SELECT count(*) FROM pronunciation_attempts").await,
        0
    );

    finish(&f.ctx, &f.talent, &sid).await;
    let (status, body) = f.ctx.answer(&f.talent, &sid, 1, Some(&wav())).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        f.ctx.count("SELECT count(*) FROM pronunciation_attempts").await,
        0
    );
    f.ctx.cleanup().await;
}

#[tokio::test]
async fn finish_waits_for_scoring_then_completes() {
    let Some(f) = fixture().await else { return };
    let (_, session) = start(&f.ctx, &f.talent, &f.set).await;
    let sid = id(&session);
    for position in 1..=3 {
        let (status, _) = f.ctx.answer(&f.talent, &sid, position, Some(&wav())).await;
        assert_eq!(status, StatusCode::ACCEPTED);
    }

    let (status, body) = finish(&f.ctx, &f.talent, &sid).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "scoring");
    assert!(body["finished_at"].is_string());
    assert!(body["score"].is_null() && body["result"].is_null());

    assert_eq!(f.ctx.drain_jobs().await, 3);
    let body = get(&f.ctx, &f.talent, &sid).await;
    assert_eq!(body["status"], "completed", "{body}");
    assert_eq!(body["score"], 75.0);
    assert!(body["level"].is_null(), "only placements get a level");
    let result = &body["result"];
    assert_eq!(result["score"], 75.0);
    assert_eq!(result["scored"], 3);
    assert_eq!(result["skipped"], 0);
    assert_eq!(result["failed"], 0);
    assert_eq!(result["weak_phonemes"][0]["phoneme"], "θ");
    assert_eq!(result["weak_phonemes"][0]["errors"], 3);
    assert_eq!(result["weak_phonemes"][0]["occurrences"], 3);
    assert_eq!(result["weak_phonemes"][0]["error_rate"], 1.0);
    assert_eq!(result["weak_phonemes"].as_array().unwrap().len(), 1);
    assert_eq!(
        body["answers"][0]["attempt"]["phonemes"][0]["status"],
        "substituted"
    );
    f.ctx.cleanup().await;
}

#[tokio::test]
async fn failed_answers_are_left_out_of_the_score() {
    let Some(f) = fixture().await else { return };
    let (_, session) = start(&f.ctx, &f.talent, &f.set).await;
    let sid = id(&session);
    f.ctx.answer(&f.talent, &sid, 1, Some(&wav())).await;
    f.ctx.drain_jobs().await;
    f.scorer.set(Err(ScoreError::Rejected("unreadable".into())));
    f.ctx.answer(&f.talent, &sid, 2, Some(&wav())).await;
    let (_, body) = finish(&f.ctx, &f.talent, &sid).await;
    assert_eq!(body["status"], "scoring");
    f.ctx.drain_jobs().await;

    let body = get(&f.ctx, &f.talent, &sid).await;
    assert_eq!(body["status"], "completed");
    // (75 + 0 skipped) / (3 − 1 failed)
    assert_eq!(body["score"], 37.5);
    assert_eq!(body["result"]["scored"], 1);
    assert_eq!(body["result"]["skipped"], 1);
    assert_eq!(body["result"]["failed"], 1);
    assert_eq!(body["answers"][1]["outcome"], "failed");
    assert_eq!(body["answers"][1]["attempt"]["error_code"], "audio_invalid");
    assert_eq!(body["answers"][2]["outcome"], "unanswered");
    f.ctx.cleanup().await;
}

#[tokio::test]
async fn finish_without_answers_completes_with_zero() {
    let Some(f) = fixture().await else { return };
    let (_, session) = start(&f.ctx, &f.talent, &f.set).await;
    let (status, body) = finish(&f.ctx, &f.talent, &id(&session)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "completed");
    assert_eq!(body["score"], 0.0);
    assert_eq!(body["result"]["skipped"], 3);
    assert_eq!(body["result"]["weak_phonemes"], json!([]));
    f.ctx.cleanup().await;
}

#[tokio::test]
async fn finalize_is_idempotent() {
    let Some(f) = fixture().await else { return };
    let (_, session) = start(&f.ctx, &f.talent, &f.set).await;
    let sid = id(&session);
    f.ctx.answer(&f.talent, &sid, 1, Some(&wav())).await;
    f.ctx.drain_jobs().await;
    let (_, first) = finish(&f.ctx, &f.talent, &sid).await;
    assert_eq!(first["status"], "completed");
    let (status, second) = finish(&f.ctx, &f.talent, &sid).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second["completed_at"], first["completed_at"]);
    assert_eq!(second["score"], 25.0); // 75 / 3

    // A redelivered score job for an answer of a completed session changes nothing.
    sqlx::query("UPDATE jobs SET status = 'queued', run_after = now()")
        .execute(&f.ctx.owner)
        .await
        .unwrap();
    f.ctx.drain_jobs().await;
    let body = get(&f.ctx, &f.talent, &sid).await;
    assert_eq!(body["completed_at"], first["completed_at"]);
    assert_eq!(f.ctx.count("SELECT count(*) FROM placement_tests").await, 0);
    f.ctx.cleanup().await;
}

#[tokio::test]
async fn session_survives_set_edits() {
    let Some(f) = fixture().await else { return };
    let (_, session) = start(&f.ctx, &f.talent, &f.set).await;
    let sid = id(&session);
    let detail = f
        .ctx
        .call(Method::GET, &format!("/v1/exam-sets/{}", f.set), &f.admin, None)
        .await
        .1;
    let first_item = detail["items"][0]["id"].as_str().unwrap().to_owned();
    let (status, _) = f
        .ctx
        .call(
            Method::PATCH,
            &format!("/v1/exam-sets/{}/items/{first_item}", f.set),
            &f.admin,
            Some(json!({"sentence": "Changed.", "ipa": "tʃeɪndʒd"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let body = get(&f.ctx, &f.talent, &sid).await;
    assert_eq!(body["answers"][0]["sentence"], "I think so.");

    let (status, _) = f
        .ctx
        .call(
            Method::DELETE,
            &format!("/v1/exam-sets/{}", f.set),
            &f.admin,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let body = get(&f.ctx, &f.talent, &sid).await;
    assert!(body["exam_set_id"].is_null());
    assert_eq!(body["title"], "Ujian 1");
    let (status, _) = f.ctx.answer(&f.talent, &sid, 1, Some(&wav())).await;
    assert_eq!(
        status,
        StatusCode::ACCEPTED,
        "a running session can still be answered"
    );
    f.ctx.cleanup().await;
}

#[tokio::test]
async fn other_users_session_is_not_found() {
    let Some(f) = fixture().await else { return };
    let (_, session) = start(&f.ctx, &f.talent, &f.set).await;
    let sid = id(&session);
    let org: uuid::Uuid = sqlx::query_scalar("SELECT organization_id FROM exam_sessions")
        .fetch_one(&f.ctx.owner)
        .await
        .unwrap();
    let peer = f.ctx.talent(org, "peer@acme.test").await;
    let (status, _) = f
        .ctx
        .call(Method::GET, &format!("/v1/exam-sessions/{sid}"), &peer, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = f.ctx.answer(&peer, &sid, 1, Some(&wav())).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = finish(&f.ctx, &peer, &sid).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, page) = f.ctx.call(Method::GET, "/v1/exam-sessions", &peer, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"], json!([]));
    assert_eq!(get(&f.ctx, &f.talent, &sid).await["status"], "in_progress");
    f.ctx.cleanup().await;
}

#[tokio::test]
async fn history_lists_own_sessions() {
    let Some(f) = fixture().await else { return };
    let other = f.ctx.exam_set(&f.admin, "Umum", "Ujian 2", &ITEMS[..1]).await;
    let (_, s1) = start(&f.ctx, &f.talent, &f.set).await;
    finish(&f.ctx, &f.talent, &id(&s1)).await;
    let (_, s2) = start(&f.ctx, &f.talent, &other).await;
    f.ctx.answer(&f.talent, &id(&s2), 1, Some(&wav())).await;

    let (status, page) = f
        .ctx
        .call(Method::GET, "/v1/exam-sessions?limit=1", &f.talent, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["items"][0]["id"], s2["id"]);
    assert_eq!(page["items"][0]["answered_count"], 1);
    assert!(page["items"][0].get("answers").is_none(), "summaries only");
    let cursor = page["next_cursor"].as_str().unwrap();
    let (_, next) = f
        .ctx
        .call(
            Method::GET,
            &format!("/v1/exam-sessions?limit=1&cursor={cursor}"),
            &f.talent,
            None,
        )
        .await;
    assert_eq!(next["items"][0]["id"], s1["id"]);
    assert_eq!(next["items"][0]["status"], "completed");
    assert!(next["next_cursor"].is_null());

    let (_, placements) = f
        .ctx
        .call(
            Method::GET,
            "/v1/exam-sessions?purpose=placement",
            &f.talent,
            None,
        )
        .await;
    assert_eq!(placements["items"], json!([]));
    f.ctx.cleanup().await;
}

#[tokio::test]
async fn practice_history_excludes_exam_attempts() {
    let Some(f) = fixture().await else { return };
    let item = f.ctx.practice_item(&f.admin, "think", "θɪŋk").await;
    let (status, practice) = f.ctx.submit_attempt(&f.talent, Some(&item), Some(&wav())).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (_, session) = start(&f.ctx, &f.talent, &f.set).await;
    f.ctx.answer(&f.talent, &id(&session), 1, Some(&wav())).await;

    let (_, page) = f
        .ctx
        .call(Method::GET, "/v1/pronunciation/attempts", &f.talent, None)
        .await;
    let items = page["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], practice["id"]);
    f.ctx.cleanup().await;
}
