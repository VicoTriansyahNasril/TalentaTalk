//! Conversation topics and ordered interview questions.
mod common;

use axum::http::{Method, StatusCode};
use common::TestCtx;
use serde_json::{Value, json};

async fn add_question(ctx: &TestCtx, auth: &str, question: &str) -> Value {
    let (status, body) = ctx
        .call(
            Method::POST,
            "/v1/interview-questions",
            auth,
            Some(json!({"question": question, "position_tag": "Backend"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body
}

async fn questions(ctx: &TestCtx, auth: &str, query: &str) -> Vec<Value> {
    let (status, body) = ctx
        .call(
            Method::GET,
            &format!("/v1/interview-questions?{query}"),
            auth,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body.as_array().unwrap().clone()
}

fn texts(list: &[Value]) -> Vec<String> {
    list.iter()
        .map(|q| q["question"].as_str().unwrap().to_owned())
        .collect()
}

fn ids(list: &[Value]) -> Vec<String> {
    list.iter()
        .map(|q| q["id"].as_str().unwrap().to_owned())
        .collect()
}

fn positions(list: &[Value]) -> Vec<i64> {
    list.iter().map(|q| q["position"].as_i64().unwrap()).collect()
}

#[tokio::test]
async fn topic_crud_and_level_filter() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    let (_, root) = ctx.platform_admin().await;
    let (status, body) = ctx
        .call(
            Method::POST,
            "/v1/conversation-topics",
            &auth,
            Some(json!({"title": "Liburan", "level": "expert"})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "unknown level: {body}");
    let (status, body) = ctx
        .call(
            Method::POST,
            "/v1/conversation-topics",
            &auth,
            Some(json!({"title": " ", "level": "beginner"})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    let (status, topic) = ctx
        .call(
            Method::POST,
            "/v1/conversation-topics",
            &auth,
            Some(json!({"title": " Liburan ", "description": "Cerita liburan", "level": "beginner"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{topic}");
    assert_eq!(topic["title"], "Liburan");
    assert_eq!(topic["scope"], "organization");
    let id = topic["id"].as_str().unwrap();
    let (status, _) = ctx
        .call(
            Method::POST,
            "/v1/conversation-topics",
            &root,
            Some(json!({"title": "Wawancara kerja", "level": "advanced"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);

    let (_, page) = ctx
        .call(Method::GET, "/v1/conversation-topics", &auth, None)
        .await;
    assert_eq!(page["items"].as_array().unwrap().len(), 2);
    let (_, page) = ctx
        .call(Method::GET, "/v1/conversation-topics?level=advanced", &auth, None)
        .await;
    let items = page["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["scope"], "global");

    let (status, updated) = ctx
        .call(
            Method::PATCH,
            &format!("/v1/conversation-topics/{id}"),
            &auth,
            Some(json!({"level": "intermediate", "description": ""})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["level"], "intermediate");
    assert!(updated["description"].is_null());

    let (status, _) = ctx
        .call(
            Method::DELETE,
            &format!("/v1/conversation-topics/{id}"),
            &auth,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = ctx
        .call(Method::GET, &format!("/v1/conversation-topics/{id}"), &auth, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    ctx.cleanup().await;
}

#[tokio::test]
async fn interview_questions_append_toggle_reorder() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    for q in ["q1", "q2", "q3"] {
        add_question(&ctx, &auth, q).await;
    }
    let list = questions(&ctx, &auth, "").await;
    assert_eq!(texts(&list), ["q1", "q2", "q3"]);
    assert_eq!(positions(&list), [1, 2, 3]);
    assert!(list.iter().all(|q| q["active"] == true));

    let q2 = list[1]["id"].as_str().unwrap();
    let (status, body) = ctx
        .call(
            Method::PATCH,
            &format!("/v1/interview-questions/{q2}"),
            &auth,
            Some(json!({"active": false})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["active"], false);
    assert_eq!(body["position_tag"], "Backend");

    let mut wanted = ids(&list);
    wanted.rotate_left(1);
    let (status, body) = ctx
        .call(
            Method::PUT,
            "/v1/interview-questions/order",
            &auth,
            Some(json!({ "ids": wanted })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let list = body.as_array().unwrap().clone();
    assert_eq!(texts(&list), ["q2", "q3", "q1"]);
    assert_eq!(positions(&list), [1, 2, 3]);

    let first = list[0]["id"].as_str().unwrap();
    let (status, _) = ctx
        .call(
            Method::DELETE,
            &format!("/v1/interview-questions/{first}"),
            &auth,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let list = questions(&ctx, &auth, "").await;
    assert_eq!(texts(&list), ["q3", "q1"]);
    assert_eq!(positions(&list), [1, 2]);
    let q4 = add_question(&ctx, &auth, "q4").await;
    assert_eq!(q4["position"], 3);
    ctx.cleanup().await;
}

#[tokio::test]
async fn interview_reorder_stale_is_conflict() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    for q in ["q1", "q2"] {
        add_question(&ctx, &auth, q).await;
    }
    let current = ids(&questions(&ctx, &auth, "").await);
    add_question(&ctx, &auth, "q3").await;
    // The client still has the old two-item list.
    let (status, body) = ctx
        .call(
            Method::PUT,
            "/v1/interview-questions/order",
            &auth,
            Some(json!({ "ids": [current[1], current[0]] })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["detail"], "Urutan sudah berubah, muat ulang");
    assert_eq!(texts(&questions(&ctx, &auth, "").await), ["q1", "q2", "q3"]);
    ctx.cleanup().await;
}

#[tokio::test]
async fn org_and_global_question_lists_are_independent() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth_a) = ctx.org_admin("Acme").await;
    let (_, auth_b) = ctx.org_admin("Beta").await;
    let (_, root) = ctx.platform_admin().await;
    add_question(&ctx, &root, "g1").await;
    add_question(&ctx, &root, "g2").await;
    let a1 = add_question(&ctx, &auth_a, "a1").await;
    assert_eq!(a1["position"], 1, "each owner's list starts at 1");
    assert_eq!(a1["scope"], "organization");
    add_question(&ctx, &auth_b, "b1").await;

    assert_eq!(texts(&questions(&ctx, &auth_a, "").await), ["a1"]);
    assert_eq!(
        texts(&questions(&ctx, &auth_a, "scope=organization").await),
        ["a1"]
    );
    let global = questions(&ctx, &auth_a, "scope=global").await;
    assert_eq!(texts(&global), ["g1", "g2"]);
    assert!(global.iter().all(|q| q["scope"] == "global"));
    assert_eq!(texts(&questions(&ctx, &root, "").await), ["g1", "g2"]);

    // Reordering the global list as platform admin leaves org lists alone.
    let mut g = ids(&global);
    g.reverse();
    let (status, _) = ctx
        .call(
            Method::PUT,
            "/v1/interview-questions/order",
            &root,
            Some(json!({ "ids": g })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        texts(&questions(&ctx, &auth_b, "scope=global").await),
        ["g2", "g1"]
    );
    assert_eq!(texts(&questions(&ctx, &auth_b, "").await), ["b1"]);

    // An org admin cannot reorder the global list through their own list endpoint.
    let (status, _) = ctx
        .call(
            Method::PUT,
            "/v1/interview-questions/order",
            &auth_a,
            Some(json!({ "ids": g })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    ctx.cleanup().await;
}

#[tokio::test]
async fn cross_org_question_is_not_found() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth_a) = ctx.org_admin("Acme").await;
    let (_, auth_b) = ctx.org_admin("Beta").await;
    let (_, root) = ctx.platform_admin().await;
    let b = add_question(&ctx, &auth_b, "b1").await;
    let g = add_question(&ctx, &root, "g1").await;
    for id in [b["id"].as_str().unwrap(), g["id"].as_str().unwrap()] {
        let uri = format!("/v1/interview-questions/{id}");
        let (status, _) = ctx
            .call(Method::PATCH, &uri, &auth_a, Some(json!({"active": false})))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = ctx.call(Method::DELETE, &uri, &auth_a, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _) = ctx
        .call(
            Method::PATCH,
            &format!("/v1/interview-questions/{}", b["id"].as_str().unwrap()),
            &root,
            Some(json!({"active": false})),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "platform manages global only");
    // Talents never manage materials.
    let gamma = ctx.create_org("Gamma").await;
    let talent = ctx.talent(gamma, "t@gamma.test").await;
    let (status, _) = ctx
        .call(Method::GET, "/v1/interview-questions", &talent, None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(texts(&questions(&ctx, &auth_b, "").await), ["b1"]);
    ctx.cleanup().await;
}
