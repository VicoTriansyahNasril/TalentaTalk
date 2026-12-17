//! `/v1/conversations*` and the reply/summary jobs (fake conversation AI, real database).

mod common;

use std::sync::{Arc, atomic::Ordering};

use axum::http::{Method, StatusCode};
use common::{FakeConversationAi, TestCtx};
use serde_json::{Value, json};
use talentatalk_api::{conversation::ai::Transcript, scoring::ScoreError};

async fn setup() -> Option<(TestCtx, Arc<FakeConversationAi>)> {
    let ctx = common::setup().await?;
    let ai = FakeConversationAi::new();
    Some((ctx.with_conversation_ai(ai.clone()), ai))
}

async fn start(ctx: &TestCtx, auth: &str, body: Value) -> (StatusCode, Value) {
    ctx.call(Method::POST, "/v1/conversations", auth, Some(body))
        .await
}

async fn session(ctx: &TestCtx, auth: &str, id: &str) -> Value {
    let (status, body) = ctx
        .call(Method::GET, &format!("/v1/conversations/{id}"), auth, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

/// Org admin + talent + a conversation on a fresh topic; returns (admin, talent, session id).
async fn conversation(ctx: &TestCtx) -> (String, String, String) {
    let (org, admin) = ctx.org_admin("Org A").await;
    let talent = ctx.talent(org, "t@a.test").await;
    let topic = ctx.topic(&admin, "Remote work", "intermediate").await;
    let (status, body) = start(ctx, &talent, json!({"kind": "conversation", "topic_id": topic})).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    (admin, talent, body["id"].as_str().unwrap().to_owned())
}

#[tokio::test]
async fn start_conversation_snapshots_topic() {
    let Some((ctx, _)) = setup().await else { return };
    let (org, admin) = ctx.org_admin("Org A").await;
    let talent = ctx.talent(org, "t@a.test").await;
    let topic = ctx.topic(&admin, "Remote work", "intermediate").await;
    let (status, body) = start(&ctx, &talent, json!({"kind": "conversation", "topic_id": topic})).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["kind"], "conversation");
    assert_eq!(body["status"], "active");
    assert_eq!(body["title"], "Remote work");
    assert_eq!(body["level"], "intermediate");
    assert_eq!(body["context"], "Remote work - Talk about it");
    assert_eq!(body["user_turns"], 0);
    let turns = body["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0]["role"], "assistant");
    assert_eq!(turns[0]["seq"], 1);
    assert_eq!(turns[0]["model_version"], "template-v1");
    assert!(turns[0]["text"].as_str().unwrap().contains("Remote work"));
    assert!(body["report"].is_null());

    // Topic edits do not change the session.
    ctx.call(
        Method::PATCH,
        &format!("/v1/conversation-topics/{topic}"),
        &admin,
        Some(json!({"title": "Changed"})),
    )
    .await;
    let id = body["id"].as_str().unwrap();
    assert_eq!(session(&ctx, &talent, id).await["title"], "Remote work");

    let (status, body) = start(&ctx, &talent, json!({"kind": "conversation"})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["errors"][0]["field"], "topic_id");
    let (_, other_admin) = ctx.org_admin("Org B").await;
    let foreign = ctx.topic(&other_admin, "Secret", "beginner").await;
    let (status, _) = start(
        &ctx,
        &talent,
        json!({"kind": "conversation", "topic_id": foreign}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    ctx.cleanup().await;
}

#[tokio::test]
async fn start_interview_uses_org_questions_then_global() {
    let Some((ctx, _)) = setup().await else { return };
    let (_, root) = ctx.platform_admin().await;
    let (org, admin) = ctx.org_admin("Org A").await;
    let talent = ctx.talent(org, "t@a.test").await;
    let (status, body) = start(&ctx, &talent, json!({"kind": "interview"})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["detail"], "Pertanyaan wawancara belum tersedia");

    ctx.question(&root, "Global question?").await;
    let (status, body) = start(&ctx, &talent, json!({"kind": "interview"})).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["questions"], json!(["Global question?"]));
    assert_eq!(body["title"], "Simulasi wawancara");
    assert_eq!(body["context"], "Job interview for: Backend");
    assert!(
        body["turns"][0]["text"]
            .as_str()
            .unwrap()
            .ends_with("First question: Global question?")
    );

    for i in 1..=6 {
        ctx.question(&admin, &format!("Own question {i}?")).await;
    }
    let (_, body) = start(&ctx, &talent, json!({"kind": "interview"})).await;
    let questions = body["questions"].as_array().unwrap();
    assert_eq!(questions.len(), 5);
    assert_eq!(questions[0], "Own question 1?");
    ctx.cleanup().await;
}

#[tokio::test]
async fn platform_admin_cannot_converse() {
    let Some((ctx, _)) = setup().await else { return };
    let (_, root) = ctx.platform_admin().await;
    let (status, _) = start(&ctx, &root, json!({"kind": "interview"})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = ctx.call(Method::GET, "/v1/conversations", &root, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    ctx.cleanup().await;
}

#[tokio::test]
async fn text_turn_gets_reply_and_feedback() {
    let Some((ctx, ai)) = setup().await else { return };
    let (_, talent, id) = conversation(&ctx).await;
    let (status, turn) = ctx
        .send_turn(&talent, &id, Some("  i like working from home  "), None)
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{turn}");
    assert_eq!(turn["role"], "user");
    assert_eq!(turn["input"], "text");
    assert_eq!(turn["status"], "queued");
    assert_eq!(turn["text"], "i like working from home");
    assert_eq!(turn["seq"], 2);
    assert_eq!(ctx.drain_jobs().await, 1);

    let body = session(&ctx, &talent, &id).await;
    let turns = body["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 3);
    let (user, reply) = (&turns[1], &turns[2]);
    assert_eq!(user["status"], "done");
    assert_eq!(
        user["grammar_issues"][0]["message"],
        "Awali kalimat dengan huruf kapital"
    );
    assert_eq!(user["feedback"], "Ok");
    assert_eq!(user["model_version"], "fake-llm");
    assert!(user["wpm"].is_null());
    assert_eq!(reply["role"], "assistant");
    assert_eq!(reply["text"], "Nice. Tell me more.");
    assert_eq!(reply["reply_to"], user["id"]);
    assert_eq!(body["user_turns"], 1);

    let seen = ai.replies.lock().unwrap()[0].clone();
    assert_eq!(seen.user_text, "i like working from home");
    assert_eq!(seen.history.len(), 1, "opening turn only");
    assert_eq!(seen.level.as_deref(), Some("intermediate"));
    assert_eq!(seen.next_question, None);
    ctx.cleanup().await;
}

#[tokio::test]
async fn audio_turn_is_transcribed_with_wpm() {
    let Some((ctx, ai)) = setup().await else { return };
    let (_, talent, id) = conversation(&ctx).await;
    let (status, turn) = ctx.send_turn(&talent, &id, None, Some(&common::wav())).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{turn}");
    assert_eq!(turn["input"], "audio");
    assert_eq!(turn["text"], "");
    assert_eq!(turn["duration_ms"], 1000);
    ctx.drain_jobs().await;
    let body = session(&ctx, &talent, &id).await;
    let user = &body["turns"][1];
    assert_eq!(user["status"], "done");
    assert_eq!(user["text"], "I worked on payments.");
    assert_eq!(user["wpm"], 120.0);
    assert_eq!(user["speech_seconds"], 2.0);
    assert_eq!(user["model_version"], "fake-stt; fake-llm");
    assert_eq!(ai.transcribe_calls.load(Ordering::SeqCst), 1);
    assert_eq!(ai.replies.lock().unwrap()[0].user_text, "I worked on payments.");

    // 60 s is the limit for spoken turns.
    let long = talentatalk_api::audio::tone_wav(61_000, 8_000);
    let (status, body) = ctx.send_turn(&talent, &id, None, Some(&long)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["errors"][0]["message"], "Rekaman maksimal 60 detik");
    ctx.cleanup().await;
}

#[tokio::test]
async fn interview_asks_next_question_then_closes() {
    let Some((ctx, ai)) = setup().await else { return };
    let (org, admin) = ctx.org_admin("Org A").await;
    let talent = ctx.talent(org, "t@a.test").await;
    ctx.question(&admin, "Tell me about yourself.").await;
    ctx.question(&admin, "Why do you want this job?").await;
    let (_, body) = start(&ctx, &talent, json!({"kind": "interview"})).await;
    let id = body["id"].as_str().unwrap().to_owned();

    ctx.send_turn(&talent, &id, Some("I am a backend developer."), None)
        .await;
    ctx.drain_jobs().await;
    ctx.send_turn(&talent, &id, Some("I like your mission."), None)
        .await;
    ctx.drain_jobs().await;
    let replies = ai.replies.lock().unwrap().clone();
    assert_eq!(
        replies[0].next_question.as_deref(),
        Some("Why do you want this job?")
    );
    assert_eq!(replies[1].next_question, None);
    assert_eq!(replies[1].history.len(), 3);
    let body = session(&ctx, &talent, &id).await;
    assert_eq!(body["turns"][4]["text"], "Thank you, that was the last question.");
    ctx.cleanup().await;
}

#[tokio::test]
async fn turn_rules() {
    let Some((ctx, _)) = setup().await else { return };
    let (_, talent, id) = conversation(&ctx).await;
    let (status, _) = ctx.send_turn(&talent, &id, None, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = ctx
        .send_turn(&talent, &id, Some("Hi."), Some(&common::wav()))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = ctx.send_turn(&talent, &id, Some(&"a".repeat(1001)), None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = ctx.send_turn(&talent, &id, None, Some(b"not a wav")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["errors"][0]["field"], "audio");

    // One pending reply at a time.
    let (status, _) = ctx.send_turn(&talent, &id, Some("First."), None).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, body) = ctx.send_turn(&talent, &id, Some("Second."), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["detail"], "Tunggu balasan sebelumnya");
    ctx.drain_jobs().await;

    // Turn cap.
    sqlx::query(
        "INSERT INTO conversation_turns (session_id, organization_id, user_id, seq, role, input, status, text)
         SELECT s.id, s.organization_id, s.user_id, 100 + g, 'user', 'text', 'done', 'x'
         FROM conversation_sessions s, generate_series(1, 19) g WHERE s.id = $1::uuid",
    )
    .bind(&id)
    .execute(&ctx.owner)
    .await
    .unwrap();
    let (status, body) = ctx.send_turn(&talent, &id, Some("Again."), None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // Ended session.
    let (status, _) = ctx
        .call(
            Method::POST,
            &format!("/v1/conversations/{id}/end"),
            &talent,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = ctx.send_turn(&talent, &id, Some("Late."), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["detail"], "Sesi sudah selesai");
    ctx.cleanup().await;
}

#[tokio::test]
async fn reply_job_is_idempotent() {
    let Some((ctx, ai)) = setup().await else { return };
    let (_, talent, id) = conversation(&ctx).await;
    ctx.send_turn(&talent, &id, Some("Hello."), None).await;
    ctx.drain_jobs().await;
    // At-least-once delivery: the same job runs again.
    sqlx::query("UPDATE jobs SET status = 'queued', run_after = now()")
        .execute(&ctx.owner)
        .await
        .unwrap();
    // Two concurrent runners as well.
    let (a, b) = tokio::join!(
        talentatalk_api::jobs::run_once(&ctx.state, 5),
        talentatalk_api::jobs::run_once(&ctx.state, 5)
    );
    assert_eq!(a.unwrap() + b.unwrap(), 1);
    assert_eq!(ai.reply_calls(), 1);
    assert_eq!(
        ctx.count("SELECT count(*) FROM conversation_turns WHERE role = 'assistant'")
            .await,
        2,
        "opening + one reply"
    );
    ctx.cleanup().await;
}

#[tokio::test]
async fn reply_job_failures() {
    let Some((ctx, ai)) = setup().await else { return };
    let (_, talent, id) = conversation(&ctx).await;

    // AI down while transcribing: the turn waits, the retry is refunded.
    *ai.transcript.lock().unwrap() = Err(ScoreError::Unavailable("down".into()));
    let (_, turn) = ctx.send_turn(&talent, &id, None, Some(&common::wav())).await;
    ctx.drain_jobs().await;
    let body = session(&ctx, &talent, &id).await;
    assert_eq!(body["turns"][1]["status"], "queued");
    assert_eq!(ctx.count("SELECT attempts::bigint FROM jobs").await, 0);

    // Unreadable audio fails the turn at once; the talent can send another one.
    *ai.transcript.lock().unwrap() = Err(ScoreError::Rejected("bad".into()));
    sqlx::query("UPDATE jobs SET run_after = now()")
        .execute(&ctx.owner)
        .await
        .unwrap();
    ctx.drain_jobs().await;
    let body = session(&ctx, &talent, &id).await;
    assert_eq!(body["turns"][1]["id"], turn["id"]);
    assert_eq!(body["turns"][1]["status"], "failed");
    assert_eq!(body["turns"][1]["error_code"], "audio_invalid");

    // Silence: no speech.
    *ai.transcript.lock().unwrap() = Ok(Transcript {
        text: String::new(),
        speech_seconds: 0.0,
        words_per_minute: 0.0,
        model_version: "fake-stt".into(),
    });
    ctx.send_turn(&talent, &id, None, Some(&common::wav())).await;
    ctx.drain_jobs().await;
    let body = session(&ctx, &talent, &id).await;
    assert_eq!(body["turns"][2]["error_code"], "no_speech");

    // The reply breaks mid-stream on the last attempt: reply_failed, no assistant turn stored.
    *ai.reply_error.lock().unwrap() = Some(ScoreError::Transient("boom".into()));
    ai.break_mid_stream.store(true, Ordering::SeqCst);
    let (status, _) = ctx.send_turn(&talent, &id, Some("Hello."), None).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    sqlx::query("UPDATE jobs SET attempts = max_attempts - 1 WHERE status = 'queued'")
        .execute(&ctx.owner)
        .await
        .unwrap();
    ctx.drain_jobs().await;
    let body = session(&ctx, &talent, &id).await;
    let turns = body["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 4);
    assert_eq!(turns[3]["error_code"], "reply_failed");
    ctx.cleanup().await;
}

#[tokio::test]
async fn end_produces_summary() {
    let Some((ctx, ai)) = setup().await else { return };
    let (_, talent, id) = conversation(&ctx).await;
    ctx.send_turn(&talent, &id, None, Some(&common::wav())).await;
    ctx.drain_jobs().await;
    // End while the second reply is still queued: the summary waits for it.
    ctx.send_turn(&talent, &id, Some("i agree"), None).await;
    let (status, body) = ctx
        .call(
            Method::POST,
            &format!("/v1/conversations/{id}/end"),
            &talent,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "summarizing");
    assert!(body["ended_at"].is_string());
    // Both jobs may run in one batch; when the summary ran first it waits (retry) for the reply.
    ctx.drain_jobs().await;
    let pending = ctx
        .count("SELECT count(*) FROM jobs WHERE kind = 'conversation.summary' AND status = 'queued'")
        .await;
    let status = session(&ctx, &talent, &id).await["status"].clone();
    assert_eq!(status, if pending == 1 { "summarizing" } else { "completed" });
    sqlx::query("UPDATE jobs SET run_after = now()")
        .execute(&ctx.owner)
        .await
        .unwrap();
    ctx.drain_jobs().await;

    let body = session(&ctx, &talent, &id).await;
    assert_eq!(body["status"], "completed", "{body}");
    assert_eq!(body["avg_wpm"], 120.0);
    let report = &body["report"];
    assert_eq!(report["user_turns"], 2);
    assert_eq!(report["spoken_turns"], 1);
    assert_eq!(report["grammar_issue_count"], 1);
    assert_eq!(report["feedback"]["comment"], "Bagus");
    assert_eq!(report["feedback"]["strengths"], json!(["Lancar"]));
    assert_eq!(ai.summarize_calls.load(Ordering::SeqCst), 1);

    // Idempotent.
    let (status, body) = ctx
        .call(
            Method::POST,
            &format!("/v1/conversations/{id}/end"),
            &talent,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "completed");
    assert_eq!(
        ctx.count("SELECT count(*) FROM jobs WHERE kind = 'conversation.summary'")
            .await,
        1
    );
    ctx.cleanup().await;
}

#[tokio::test]
async fn end_without_ai_still_completes() {
    let Some((ctx, ai)) = setup().await else { return };
    let (_, talent, id) = conversation(&ctx).await;
    ctx.send_turn(&talent, &id, Some("Hello."), None).await;
    ctx.drain_jobs().await;
    *ai.summary.lock().unwrap() = Err(ScoreError::Rejected("no".into()));
    ctx.call(
        Method::POST,
        &format!("/v1/conversations/{id}/end"),
        &talent,
        None,
    )
    .await;
    ctx.drain_jobs().await;
    let body = session(&ctx, &talent, &id).await;
    assert_eq!(body["status"], "completed");
    assert!(body["report"]["feedback"].is_null());
    assert_eq!(body["report"]["user_turns"], 1);
    assert!(body["avg_wpm"].is_null());

    // Nothing said: completes without calling the AI.
    let (_, talent2, id2) = {
        let (org, admin) = ctx.org_admin("Org B").await;
        let t = ctx.talent(org, "t@b.test").await;
        let topic = ctx.topic(&admin, "Meetings", "beginner").await;
        let (_, b) = start(&ctx, &t, json!({"kind": "conversation", "topic_id": topic})).await;
        (admin, t, b["id"].as_str().unwrap().to_owned())
    };
    let before = ai.summarize_calls.load(Ordering::SeqCst);
    ctx.call(
        Method::POST,
        &format!("/v1/conversations/{id2}/end"),
        &talent2,
        None,
    )
    .await;
    ctx.drain_jobs().await;
    let body = session(&ctx, &talent2, &id2).await;
    assert_eq!(body["status"], "completed");
    assert_eq!(body["report"]["user_turns"], 0);
    assert_eq!(ai.summarize_calls.load(Ordering::SeqCst), before);
    ctx.cleanup().await;
}

#[tokio::test]
async fn other_users_session_is_not_found() {
    let Some((ctx, _)) = setup().await else { return };
    let (_, _, id) = conversation(&ctx).await;
    let org: uuid::Uuid = sqlx::query_scalar("SELECT organization_id FROM conversation_sessions")
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let other = ctx.talent(org, "other@a.test").await;
    let (status, _) = ctx
        .call(Method::GET, &format!("/v1/conversations/{id}"), &other, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = ctx.send_turn(&other, &id, Some("Hi."), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = ctx
        .call(Method::POST, &format!("/v1/conversations/{id}/end"), &other, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    ctx.cleanup().await;
}

#[tokio::test]
async fn history_lists_own_sessions() {
    let Some((ctx, _)) = setup().await else { return };
    let (admin, talent, id) = conversation(&ctx).await;
    ctx.question(&admin, "Why us?").await;
    let (_, interview) = start(&ctx, &talent, json!({"kind": "interview"})).await;
    ctx.send_turn(&talent, &id, Some("Hello."), None).await;

    let (status, page) = ctx.call(Method::GET, "/v1/conversations", &talent, None).await;
    assert_eq!(status, StatusCode::OK);
    let items = page["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["id"], interview["id"], "newest first");
    assert_eq!(items[1]["user_turns"], 1);
    assert!(items[0].get("turns").is_none());

    let (_, page) = ctx
        .call(Method::GET, "/v1/conversations?kind=interview", &talent, None)
        .await;
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    let (_, page) = ctx
        .call(Method::GET, "/v1/conversations?limit=1", &talent, None)
        .await;
    let cursor = page["next_cursor"].as_str().unwrap().to_owned();
    let (_, page) = ctx
        .call(
            Method::GET,
            &format!("/v1/conversations?limit=1&cursor={cursor}"),
            &talent,
            None,
        )
        .await;
    assert_eq!(page["items"][0]["id"], id.as_str());

    let org: uuid::Uuid = sqlx::query_scalar("SELECT organization_id FROM conversation_sessions LIMIT 1")
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let other = ctx.talent(org, "other@a.test").await;
    let (_, page) = ctx.call(Method::GET, "/v1/conversations", &other, None).await;
    assert!(page["items"].as_array().unwrap().is_empty());
    ctx.cleanup().await;
}

#[tokio::test]
async fn turn_audio_goes_to_object_store() {
    let Some((ctx, _ai)) = setup().await else { return };
    let (_, talent, id) = conversation(&ctx).await;
    let (status, turn) = ctx.send_turn(&talent, &id, None, Some(&common::wav())).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{turn}");
    let turn_id = turn["id"].as_str().unwrap();
    let (org, user, key, inline): (uuid::Uuid, uuid::Uuid, Option<String>, Option<Vec<u8>>) = sqlx::query_as(
        "SELECT organization_id, user_id, object_key, data FROM conversation_audio WHERE turn_id = $1::uuid",
    )
    .bind(turn_id)
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    assert!(inline.is_none());
    let expected = format!("audio/conversation/{org}/{user}/{turn_id}.wav");
    assert_eq!(key.as_deref(), Some(expected.as_str()));
    assert_eq!(ctx.store.keys(), [expected]);
    // The reply job transcribes from the store.
    ctx.drain_jobs().await;
    let body = session(&ctx, &talent, &id).await;
    assert_eq!(body["turns"][1]["status"], "done", "{body}");

    // Store down: the turn is refused and nothing is queued.
    ctx.store.set_failing(true);
    let before = ctx.count("SELECT count(*) FROM conversation_turns").await;
    let (status, _) = ctx.send_turn(&talent, &id, None, Some(&common::wav())).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(ctx.count("SELECT count(*) FROM conversation_turns").await, before);
    ctx.cleanup().await;
}
