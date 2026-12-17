//! Read-only material catalog: own organization + global content, active exam sets only.
mod common;

use axum::http::{Method, StatusCode};
use common::TestCtx;
use serde_json::{Value, json};

async fn post(ctx: &TestCtx, auth: &str, uri: &str, body: Value) -> Value {
    let (status, created) = ctx.call(Method::POST, uri, auth, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{uri}: {created}");
    created
}

async fn word(ctx: &TestCtx, auth: &str, kind: &str, category: &str, text: &str) -> Value {
    post(
        ctx,
        auth,
        "/v1/pronunciation-items",
        json!({"kind": kind, "category": category, "text": text, "ipa": "x"}),
    )
    .await
}

async fn get(ctx: &TestCtx, auth: &str, uri: &str) -> Value {
    let (status, body) = ctx.call(Method::GET, uri, auth, None).await;
    assert_eq!(status, StatusCode::OK, "{uri}: {body}");
    body
}

fn sorted(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut v: Vec<String> = values.into_iter().collect();
    v.sort();
    v
}

fn field(list: &Value, key: &str) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|i| i[key].as_str().unwrap().to_owned())
        .collect()
}

/// Exam set with `n` items.
async fn exam_set(ctx: &TestCtx, auth: &str, title: &str, n: usize, active: bool) -> String {
    let set = post(
        ctx,
        auth,
        "/v1/exam-sets",
        json!({"category": "Umum", "title": title, "active": active}),
    )
    .await;
    let id = set["id"].as_str().unwrap().to_owned();
    for i in 0..n {
        post(
            ctx,
            auth,
            &format!("/v1/exam-sets/{id}/items"),
            json!({"sentence": format!("s{i}"), "ipa": "x"}),
        )
        .await;
    }
    id
}

#[tokio::test]
async fn catalog_shows_global_and_own_org_only() {
    let Some(ctx) = common::setup().await else { return };
    let (org_a, admin_a) = ctx.org_admin("Acme").await;
    let (_, admin_b) = ctx.org_admin("Beta").await;
    let (_, root) = ctx.platform_admin().await;
    let talent = ctx.talent(org_a, "t@acme.test").await;
    word(&ctx, &root, "word", "æ", "global-word").await;
    word(&ctx, &admin_a, "word", "æ", "a-word").await;
    word(&ctx, &admin_b, "word", "æ", "b-word").await;
    post(
        &ctx,
        &root,
        "/v1/conversation-topics",
        json!({"title": "G", "level": "beginner"}),
    )
    .await;
    post(
        &ctx,
        &admin_a,
        "/v1/conversation-topics",
        json!({"title": "A", "level": "advanced"}),
    )
    .await;
    post(
        &ctx,
        &admin_b,
        "/v1/conversation-topics",
        json!({"title": "B", "level": "beginner"}),
    )
    .await;
    exam_set(&ctx, &root, "Global", 1, true).await;
    exam_set(&ctx, &admin_a, "Milik A", 1, true).await;
    let b_set = exam_set(&ctx, &admin_b, "Milik B", 1, true).await;

    let page = get(&ctx, &talent, "/v1/catalog/pronunciation").await;
    assert_eq!(sorted(field(&page["items"], "text")), ["a-word", "global-word"]);
    let topics = get(&ctx, &talent, "/v1/catalog/conversation-topics").await;
    assert_eq!(field(&topics, "title"), ["G", "A"], "easiest level first");
    let topics = get(&ctx, &talent, "/v1/catalog/conversation-topics?level=advanced").await;
    assert_eq!(field(&topics, "title"), ["A"]);
    let sets = get(&ctx, &talent, "/v1/catalog/exam-sets").await;
    assert_eq!(sorted(field(&sets, "title")), ["Global", "Milik A"]);
    let (status, _) = ctx
        .call(
            Method::GET,
            &format!("/v1/catalog/exam-sets/{b_set}"),
            &talent,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Admins can browse the catalog too; the platform admin sees global content only.
    let page = get(&ctx, &admin_b, "/v1/catalog/pronunciation").await;
    assert_eq!(sorted(field(&page["items"], "text")), ["b-word", "global-word"]);
    let page = get(&ctx, &root, "/v1/catalog/pronunciation").await;
    assert_eq!(field(&page["items"], "text"), ["global-word"]);
    ctx.cleanup().await;
}

#[tokio::test]
async fn catalog_hides_inactive_and_empty_exam_sets() {
    let Some(ctx) = common::setup().await else { return };
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let shown = exam_set(&ctx, &admin, "Aktif", 2, true).await;
    let inactive = exam_set(&ctx, &admin, "Nonaktif", 1, false).await;
    exam_set(&ctx, &admin, "Kosong", 0, true).await;

    let sets = get(&ctx, &talent, "/v1/catalog/exam-sets").await;
    assert_eq!(field(&sets, "title"), ["Aktif"]);
    assert_eq!(sets[0]["item_count"], 2);
    let detail = get(&ctx, &talent, &format!("/v1/catalog/exam-sets/{shown}")).await;
    assert_eq!(field(&detail["items"], "sentence"), ["s0", "s1"]);
    let (status, _) = ctx
        .call(
            Method::GET,
            &format!("/v1/catalog/exam-sets/{inactive}"),
            &talent,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Deactivating hides a set immediately.
    let (status, _) = ctx
        .call(
            Method::PATCH,
            &format!("/v1/exam-sets/{shown}"),
            &admin,
            Some(json!({"active": false})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(get(&ctx, &talent, "/v1/catalog/exam-sets").await, json!([]));
    ctx.cleanup().await;
}

#[tokio::test]
async fn catalog_categories_count_items() {
    let Some(ctx) = common::setup().await else { return };
    let (org, admin) = ctx.org_admin("Acme").await;
    let (_, root) = ctx.platform_admin().await;
    let talent = ctx.talent(org, "t@acme.test").await;
    word(&ctx, &admin, "word", "æ", "cat").await;
    word(&ctx, &root, "word", "æ", "bat").await;
    word(&ctx, &admin, "word", "i-ɪ", "ship").await;
    word(&ctx, &admin, "phoneme", "æ", "æ").await;

    let all = get(&ctx, &talent, "/v1/catalog/pronunciation/categories").await;
    let mut got: Vec<(String, String, i64)> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["kind"].as_str().unwrap().to_owned(),
                c["category"].as_str().unwrap().to_owned(),
                c["item_count"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(got[0].0, "phoneme", "sorted by kind: phoneme, word, sentence");
    // Category order within a kind follows the database collation; compare as a set.
    got[1..].sort();
    assert_eq!(
        got,
        [
            ("phoneme".into(), "æ".into(), 1),
            ("word".into(), "i-ɪ".into(), 1),
            ("word".into(), "æ".into(), 2),
        ]
    );
    let words = get(&ctx, &talent, "/v1/catalog/pronunciation/categories?kind=word").await;
    assert_eq!(words.as_array().unwrap().len(), 2);
    ctx.cleanup().await;
}

#[tokio::test]
async fn catalog_paginates_oldest_first() {
    let Some(ctx) = common::setup().await else { return };
    let (org, admin) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    for t in ["w1", "w2", "w3", "w4", "w5"] {
        word(&ctx, &admin, "word", "æ", t).await;
    }
    let first = get(&ctx, &talent, "/v1/catalog/pronunciation?kind=word&limit=2").await;
    assert_eq!(field(&first["items"], "text"), ["w1", "w2"]);
    let cursor = first["next_cursor"].as_str().unwrap();
    let second = get(
        &ctx,
        &talent,
        &format!("/v1/catalog/pronunciation?kind=word&limit=2&cursor={cursor}"),
    )
    .await;
    assert_eq!(field(&second["items"], "text"), ["w3", "w4"]);
    let cursor = second["next_cursor"].as_str().unwrap();
    let last = get(
        &ctx,
        &talent,
        &format!("/v1/catalog/pronunciation?kind=word&limit=2&cursor={cursor}"),
    )
    .await;
    assert_eq!(field(&last["items"], "text"), ["w5"]);
    assert!(last["next_cursor"].is_null());
    ctx.cleanup().await;
}
