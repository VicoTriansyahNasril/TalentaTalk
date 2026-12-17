//! Progress statistics, unified history, admin talent views and the analytics overview.

mod common;

use axum::http::{Method, StatusCode};
use common::{PW, TestCtx, bearer};
use serde_json::Value;
use uuid::Uuid;

/// Practice attempt `days_ago` days back; `score = None` → failed attempt.
async fn attempt(ctx: &TestCtx, org: Uuid, user: Uuid, score: Option<f32>, days_ago: i32) -> Uuid {
    let (status, error) = if score.is_some() {
        ("done", None)
    } else {
        ("failed", Some("scoring_failed"))
    };
    sqlx::query_scalar(
        "INSERT INTO pronunciation_attempts
           (organization_id, user_id, kind, target_text, target_ipa, duration_ms, status, score,
            phonemes, error_code, created_at)
         VALUES ($1, $2, 'word', 'think', 'θɪŋk', 900, $3, $4,
                 CASE WHEN $4::real IS NULL THEN NULL ELSE '[]'::jsonb END, $5,
                 now() - make_interval(days => $6))
         RETURNING id",
    )
    .bind(org)
    .bind(user)
    .bind(status)
    .bind(score)
    .bind(error)
    .bind(days_ago)
    .fetch_one(&ctx.owner)
    .await
    .unwrap()
}

async fn exam(ctx: &TestCtx, org: Uuid, user: Uuid, purpose: &str, score: f32) -> Uuid {
    let level = (purpose == "placement").then_some("intermediate");
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO exam_sessions (organization_id, user_id, purpose, title, category, status,
                                    item_count, score, level, finished_at, completed_at)
         VALUES ($1, $2, $3, 'Set A', 'umum', 'completed', 1, $4, $5, now(), now()) RETURNING id",
    )
    .bind(org)
    .bind(user)
    .bind(purpose)
    .bind(score)
    .bind(level)
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO exam_answers (session_id, organization_id, user_id, position, sentence, ipa)
         VALUES ($1, $2, $3, 1, 'Hello there', 'həˈloʊ ðɛr')",
    )
    .bind(id)
    .bind(org)
    .bind(user)
    .execute(&ctx.owner)
    .await
    .unwrap();
    if purpose == "placement" {
        sqlx::query(
            "INSERT INTO placement_tests (organization_id, user_id, session_id, status, score, level)
             VALUES ($1, $2, $3, 'completed', $4, 'intermediate')",
        )
        .bind(org)
        .bind(user)
        .bind(id)
        .bind(score)
        .execute(&ctx.owner)
        .await
        .unwrap();
    }
    id
}

async fn conversation(ctx: &TestCtx, org: Uuid, user: Uuid, kind: &str, wpm: Option<f32>) -> Uuid {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO conversation_sessions (organization_id, user_id, kind, title, status, avg_wpm,
                                           ended_at, completed_at)
         VALUES ($1, $2, $3, 'Remote work', 'completed', $4, now(), now()) RETURNING id",
    )
    .bind(org)
    .bind(user)
    .bind(kind)
    .bind(wpm)
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO conversation_turns (session_id, organization_id, user_id, seq, role, input, status, text)
         VALUES ($1, $2, $3, 1, 'user', 'text', 'done', 'Hello')",
    )
    .bind(id)
    .bind(org)
    .bind(user)
    .execute(&ctx.owner)
    .await
    .unwrap();
    id
}

/// (user id, bearer) of a new talent.
async fn talent(ctx: &TestCtx, org: Uuid, email: &str) -> (Uuid, String) {
    let id = ctx.create_user(email, PW, Some((org, "talent")), false).await;
    (id, bearer(&ctx.token(email, PW).await))
}

async fn get(ctx: &TestCtx, uri: &str, auth: &str) -> (StatusCode, Value) {
    ctx.call(Method::GET, uri, auth, None).await
}

#[tokio::test]
async fn stats_empty_user() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Org A").await;
    let (_, t) = talent(&ctx, org, "t@a.test").await;
    let (status, body) = get(&ctx, "/v1/me/progress", &t).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["placement"]["status"], "none");
    assert_eq!(body["practice"]["scored"], 0);
    assert!(body["practice"]["average_score"].is_null());
    assert_eq!(body["exams"]["completed"], 0);
    assert_eq!(body["conversations"]["interviews"], 0);
    assert_eq!(body["activity"]["streak_days"], 0);
    assert_eq!(body["activity"]["daily"].as_array().unwrap().len(), 14);
    assert!(body["activity"]["last_active_at"].is_null());
    let (status, body) = get(&ctx, "/v1/me/history", &t).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["items"].as_array().unwrap().len(), 0);
    ctx.cleanup().await;
}

#[tokio::test]
async fn stats_average_ignores_failed() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Org A").await;
    let (id, t) = talent(&ctx, org, "t@a.test").await;
    attempt(&ctx, org, id, Some(80.0), 0).await;
    attempt(&ctx, org, id, Some(65.5), 0).await;
    attempt(&ctx, org, id, None, 0).await;
    exam(&ctx, org, id, "placement", 62.0).await;
    exam(&ctx, org, id, "exam", 70.0).await;
    exam(&ctx, org, id, "exam", 90.0).await;
    conversation(&ctx, org, id, "conversation", Some(110.0)).await;
    conversation(&ctx, org, id, "interview", Some(130.0)).await;
    conversation(&ctx, org, id, "interview", None).await;
    let (_, body) = get(&ctx, "/v1/me/progress", &t).await;
    assert_eq!(body["placement"]["status"], "completed");
    assert_eq!(body["placement"]["level"], "intermediate");
    assert_eq!(body["practice"]["scored"], 2);
    assert_eq!(body["practice"]["average_score"], 72.8);
    assert_eq!(body["practice"]["best_score"], 80.0);
    assert_eq!(body["exams"]["completed"], 2, "placement is not an exam");
    assert_eq!(body["exams"]["average_score"], 80.0);
    assert_eq!(body["exams"]["latest_score"], 90.0);
    assert_eq!(body["conversations"]["conversations"], 1);
    assert_eq!(body["conversations"]["interviews"], 2);
    assert_eq!(body["conversations"]["average_wpm"], 120.0);
    ctx.cleanup().await;
}

#[tokio::test]
async fn stats_activity_and_streak() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Org A").await;
    let (id, t) = talent(&ctx, org, "t@a.test").await;
    for days in [0, 1, 1, 2, 5, 40] {
        attempt(&ctx, org, id, Some(50.0), days).await;
    }
    let (_, body) = get(&ctx, "/v1/me/progress", &t).await;
    let a = &body["activity"];
    // Today counts in Asia/Jakarta; rows "now - n days" fall n days back there too.
    assert_eq!(a["streak_days"], 3, "{a}");
    assert_eq!(a["active_days_30"], 4);
    let daily = a["daily"].as_array().unwrap();
    assert_eq!(daily[13]["count"], 1);
    assert_eq!(daily[12]["count"], 2);
    assert_eq!(daily[8]["count"], 1);
    assert!(a["last_active_at"].is_string());
    ctx.cleanup().await;
}

#[tokio::test]
async fn history_pages_across_kinds() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Org A").await;
    let (id, t) = talent(&ctx, org, "t@a.test").await;
    let (other, _) = talent(&ctx, org, "o@a.test").await;
    let mut expected = Vec::new();
    for i in 0..3 {
        expected.push(attempt(&ctx, org, id, Some(60.0 + i as f32), 0).await);
        expected.push(exam(&ctx, org, id, if i == 0 { "placement" } else { "exam" }, 70.0).await);
        expected.push(
            conversation(
                &ctx,
                org,
                id,
                if i == 2 { "interview" } else { "conversation" },
                Some(100.0),
            )
            .await,
        );
        attempt(&ctx, org, other, Some(10.0), 0).await;
    }
    expected.reverse();
    let mut seen = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let uri = match &cursor {
            Some(c) => format!("/v1/me/history?limit=4&cursor={c}"),
            None => "/v1/me/history?limit=4".to_owned(),
        };
        let (status, body) = get(&ctx, &uri, &t).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        for item in body["items"].as_array().unwrap() {
            seen.push(item["id"].as_str().unwrap().parse::<Uuid>().unwrap());
        }
        match body["next_cursor"].as_str() {
            Some(c) => cursor = Some(c.to_owned()),
            None => break,
        }
    }
    assert_eq!(seen, expected, "newest first, no gaps, no other user's rows");
    let (_, body) = get(&ctx, "/v1/me/history?limit=1", &t).await;
    let first = &body["items"][0];
    assert_eq!(first["kind"], "interview");
    assert_eq!(first["wpm"], 100.0);
    assert_eq!(first["status"], "completed");
    ctx.cleanup().await;
}

#[tokio::test]
async fn history_filters_kind() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Org A").await;
    let (id, t) = talent(&ctx, org, "t@a.test").await;
    attempt(&ctx, org, id, Some(60.0), 0).await;
    exam(&ctx, org, id, "placement", 55.0).await;
    exam(&ctx, org, id, "exam", 75.0).await;
    conversation(&ctx, org, id, "interview", None).await;
    for (kind, n) in [
        ("practice", 1),
        ("exam", 1),
        ("placement", 1),
        ("conversation", 0),
        ("interview", 1),
    ] {
        let (status, body) = get(&ctx, &format!("/v1/me/history?kind={kind}"), &t).await;
        assert_eq!(status, StatusCode::OK);
        let items = body["items"].as_array().unwrap();
        assert_eq!(items.len(), n, "{kind}");
        assert!(items.iter().all(|i| i["kind"] == kind));
    }
    let (_, body) = get(&ctx, "/v1/me/history?kind=placement", &t).await;
    assert_eq!(body["items"][0]["level"], "intermediate");
    ctx.cleanup().await;
}

#[tokio::test]
async fn admin_progress_is_org_scoped() {
    let Some(ctx) = common::setup().await else { return };
    let (a, admin_a) = ctx.org_admin("Org A").await;
    let (b, admin_b) = ctx.org_admin("Org B").await;
    let (ta, talent_a) = talent(&ctx, a, "t@a.test").await;
    let (tb, _) = talent(&ctx, b, "t@b.test").await;
    attempt(&ctx, a, ta, Some(90.0), 0).await;
    attempt(&ctx, b, tb, Some(20.0), 0).await;
    let admin_a_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = 'admin@org-a.test'")
        .fetch_one(&ctx.owner)
        .await
        .unwrap();

    let (status, body) = get(&ctx, &format!("/v1/talents/{ta}/progress"), &admin_a).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["practice"]["best_score"], 90.0);
    let (status, body) = get(&ctx, &format!("/v1/talents/{ta}/history"), &admin_a).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["items"].as_array().unwrap().len(), 1);

    for (who, id) in [
        (&admin_a, tb),
        (&admin_b, ta),
        (&admin_a, admin_a_id),
        (&admin_a, Uuid::now_v7()),
    ] {
        for path in ["progress", "history"] {
            let (status, _) = get(&ctx, &format!("/v1/talents/{id}/{path}"), who).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path} {id}");
        }
    }
    let (status, _) = get(&ctx, &format!("/v1/talents/{ta}/progress"), &talent_a).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    ctx.cleanup().await;
}

#[tokio::test]
async fn admin_reads_exam_and_conversation_detail() {
    let Some(ctx) = common::setup().await else { return };
    let (a, admin_a) = ctx.org_admin("Org A").await;
    let (_, admin_b) = ctx.org_admin("Org B").await;
    let (ta, _) = talent(&ctx, a, "t@a.test").await;
    let (tb, _) = talent(&ctx, a, "u@a.test").await;
    let session = exam(&ctx, a, ta, "exam", 88.0).await;
    let conv = conversation(&ctx, a, ta, "interview", Some(120.0)).await;

    let (status, body) = get(
        &ctx,
        &format!("/v1/talents/{ta}/exam-sessions/{session}"),
        &admin_a,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["score"], 88.0);
    assert_eq!(body["answers"].as_array().unwrap().len(), 1);
    let (status, body) = get(&ctx, &format!("/v1/talents/{ta}/conversations/{conv}"), &admin_a).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["turns"][0]["text"], "Hello");

    // Wrong talent for the session, or another organization's admin → 404.
    for (who, talent, uri) in [
        (&admin_a, tb, format!("exam-sessions/{session}")),
        (&admin_a, tb, format!("conversations/{conv}")),
        (&admin_b, ta, format!("exam-sessions/{session}")),
        (&admin_b, ta, format!("conversations/{conv}")),
    ] {
        let (status, _) = get(&ctx, &format!("/v1/talents/{talent}/{uri}"), who).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
    ctx.cleanup().await;
}

#[tokio::test]
async fn admin_own_lists_stay_private() {
    let Some(ctx) = common::setup().await else { return };
    let (a, admin) = ctx.org_admin("Org A").await;
    let (ta, _) = talent(&ctx, a, "t@a.test").await;
    let att = attempt(&ctx, a, ta, Some(70.0), 0).await;
    let session = exam(&ctx, a, ta, "exam", 70.0).await;
    let conv = conversation(&ctx, a, ta, "conversation", None).await;
    for uri in [
        "/v1/pronunciation/attempts",
        "/v1/exam-sessions",
        "/v1/conversations",
        "/v1/me/history",
    ] {
        let (status, body) = get(&ctx, uri, &admin).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert_eq!(body["items"].as_array().unwrap().len(), 0, "{uri}: {body}");
    }
    for uri in [
        format!("/v1/pronunciation/attempts/{att}"),
        format!("/v1/exam-sessions/{session}"),
        format!("/v1/conversations/{conv}"),
    ] {
        let (status, _) = get(&ctx, &uri, &admin).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
    let (_, body) = get(&ctx, "/v1/me/progress", &admin).await;
    assert_eq!(body["practice"]["scored"], 0);
    ctx.cleanup().await;
}

#[tokio::test]
async fn platform_admin_has_no_progress() {
    let Some(ctx) = common::setup().await else { return };
    let (_, root) = ctx.platform_admin().await;
    for uri in ["/v1/me/progress", "/v1/me/history", "/v1/analytics/overview"] {
        let (status, _) = get(&ctx, uri, &root).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }
    ctx.cleanup().await;
}

#[tokio::test]
async fn analytics_overview_counts_own_talents() {
    let Some(ctx) = common::setup().await else { return };
    let (a, admin) = ctx.org_admin("Org A").await;
    let (b, _) = ctx.org_admin("Org B").await;
    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = 'admin@org-a.test'")
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let (t1, talent_token) = talent(&ctx, a, "ana@a.test").await;
    let (t2, _) = talent(&ctx, a, "budi@a.test").await;
    let (t3, _) = talent(&ctx, a, "cici@a.test").await;
    sqlx::query("UPDATE org_memberships SET disabled_at = now() WHERE user_id = $1")
        .bind(t3)
        .execute(&ctx.owner)
        .await
        .unwrap();
    let (tb, _) = talent(&ctx, b, "x@b.test").await;
    // Materials: one own + one global pronunciation item, one other org's.
    for org in [Some(a), None, Some(b)] {
        sqlx::query(
            "INSERT INTO pronunciation_items (organization_id, kind, category, text, ipa)
             VALUES ($1, 'word', 'Umum', $2, 'θɪŋk')",
        )
        .bind(org)
        .bind(format!("think-{}", Uuid::now_v7()))
        .execute(&ctx.owner)
        .await
        .unwrap();
    }
    // t1: 3 scored attempts avg 90 + 1 conversation; t2: 4 attempts avg 70 + an exam;
    // t3 (deactivated): 2 attempts (below the minimum). Admin and org B: ignored.
    for s in [85.0, 90.0, 95.0] {
        attempt(&ctx, a, t1, Some(s), 0).await;
    }
    conversation(&ctx, a, t1, "conversation", Some(100.0)).await;
    for s in [60.0, 70.0, 80.0, 70.0] {
        attempt(&ctx, a, t2, Some(s), 1).await;
    }
    exam(&ctx, a, t2, "exam", 75.0).await;
    attempt(&ctx, a, t3, Some(100.0), 3).await;
    attempt(&ctx, a, t3, Some(100.0), 3).await;
    attempt(&ctx, a, t3, Some(100.0), 60).await;
    for _ in 0..5 {
        attempt(&ctx, a, admin_id, Some(100.0), 0).await;
        attempt(&ctx, b, tb, Some(100.0), 0).await;
    }

    let (status, body) = get(&ctx, "/v1/analytics/overview", &admin).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let totals = &body["totals"];
    assert_eq!(totals["talents"], 3);
    assert_eq!(totals["active_talents"], 2);
    assert_eq!(totals["pronunciation_items"], 2);
    assert_eq!(body["active_learners_7d"], 3);

    let activity = body["activity"].as_array().unwrap();
    assert_eq!(activity.len(), 14);
    let today = &activity[13];
    assert_eq!(today["practice"], 3);
    assert_eq!(today["conversations"], 1);
    assert_eq!(today["exams"], 1);
    assert_eq!(activity[12]["practice"], 4);

    let recent = body["recent"].as_array().unwrap();
    assert_eq!(recent.len(), 10);
    assert!(
        recent
            .iter()
            .all(|r| r["talent_id"] != admin_id.to_string() && r["talent_id"] != tb.to_string())
    );
    assert_eq!(recent[0]["talent_name"], "budi");
    assert_eq!(recent[0]["kind"], "exam");

    let active: Vec<&str> = body["top_active"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert_eq!(active, ["budi", "ana", "cici"]);
    let scoring = body["top_scoring"].as_array().unwrap();
    assert_eq!(scoring.len(), 2, "cici has only 2 attempts in 30 days");
    assert_eq!(scoring[0]["name"], "ana");
    assert_eq!(scoring[0]["average_score"], 90.0);
    assert_eq!(scoring[1]["scored_attempts"], 4);

    let (status, _) = get(&ctx, "/v1/analytics/overview", &talent_token).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    ctx.cleanup().await;
}
