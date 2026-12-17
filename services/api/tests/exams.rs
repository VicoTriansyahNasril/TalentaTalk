//! Exam sets and their atomically ordered items.
mod common;

use axum::http::{Method, StatusCode};
use common::TestCtx;
use futures::future::join_all;
use serde_json::{Value, json};

async fn new_set(ctx: &TestCtx, auth: &str, title: &str) -> String {
    let (status, body) = ctx
        .call(
            Method::POST,
            "/v1/exam-sets",
            auth,
            Some(json!({"category": "Umum", "title": title})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["id"].as_str().unwrap().to_owned()
}

async fn add(ctx: &TestCtx, auth: &str, set: &str, sentence: &str) -> (StatusCode, Value) {
    ctx.call(
        Method::POST,
        &format!("/v1/exam-sets/{set}/items"),
        auth,
        Some(json!({"sentence": sentence, "ipa": "x"})),
    )
    .await
}

async fn detail(ctx: &TestCtx, auth: &str, set: &str) -> Value {
    let (status, body) = ctx
        .call(Method::GET, &format!("/v1/exam-sets/{set}"), auth, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

/// (sentence, position) pairs in list order.
fn order(detail: &Value) -> Vec<(String, i64)> {
    detail["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["sentence"].as_str().unwrap().to_owned(),
                i["position"].as_i64().unwrap(),
            )
        })
        .collect()
}

fn ids(detail: &Value) -> Vec<String> {
    detail["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_owned())
        .collect()
}

fn assert_dense(detail: &Value) {
    let positions: Vec<i64> = order(detail).into_iter().map(|(_, p)| p).collect();
    let expected: Vec<i64> = (1..=positions.len() as i64).collect();
    assert_eq!(positions, expected, "positions must be 1..n");
}

async fn reorder(ctx: &TestCtx, auth: &str, set: &str, ids: &[String]) -> (StatusCode, Value) {
    ctx.call(
        Method::PUT,
        &format!("/v1/exam-sets/{set}/items/order"),
        auth,
        Some(json!({ "ids": ids })),
    )
    .await
}

#[tokio::test]
async fn exam_set_crud_and_toggle() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    let (status, body) = ctx
        .call(
            Method::POST,
            "/v1/exam-sets",
            &auth,
            Some(json!({"category": " ", "title": ""})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    let set = new_set(&ctx, &auth, " Ujian 1 ").await;
    let got = detail(&ctx, &auth, &set).await;
    assert_eq!(got["title"], "Ujian 1");
    assert_eq!(got["active"], true);
    assert_eq!(got["scope"], "organization");
    assert_eq!(got["item_count"], 0);
    assert_eq!(got["items"], json!([]));

    let (status, body) = ctx
        .call(
            Method::PATCH,
            &format!("/v1/exam-sets/{set}"),
            &auth,
            Some(json!({"active": false})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["active"], false);
    assert_eq!(body["title"], "Ujian 1");

    let (status, page) = ctx.call(Method::GET, "/v1/exam-sets?q=ujian", &auth, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"].as_array().unwrap().len(), 1);

    let (status, _) = ctx
        .call(Method::DELETE, &format!("/v1/exam-sets/{set}"), &auth, None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = ctx
        .call(Method::GET, &format!("/v1/exam-sets/{set}"), &auth, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    ctx.cleanup().await;
}

#[tokio::test]
async fn items_append_delete_compact() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    let set = new_set(&ctx, &auth, "Ujian").await;
    for s in ["a", "b", "c"] {
        let (status, body) = add(&ctx, &auth, &set, s).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let (status, body) = ctx
        .call(
            Method::POST,
            &format!("/v1/exam-sets/{set}/items"),
            &auth,
            Some(json!({"sentence": "d", "ipa": " "})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    let d = detail(&ctx, &auth, &set).await;
    assert_eq!(d["item_count"], 3);
    assert_eq!(order(&d), [("a".into(), 1), ("b".into(), 2), ("c".into(), 3)]);
    let b = ids(&d)[1].clone();

    let (status, body) = ctx
        .call(
            Method::PATCH,
            &format!("/v1/exam-sets/{set}/items/{b}"),
            &auth,
            Some(json!({"sentence": "B"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["sentence"], "B");
    assert_eq!(body["position"], 2);

    let (status, _) = ctx
        .call(
            Method::DELETE,
            &format!("/v1/exam-sets/{set}/items/{b}"),
            &auth,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let d = detail(&ctx, &auth, &set).await;
    assert_eq!(order(&d), [("a".into(), 1), ("c".into(), 2)]);

    let (_, e) = add(&ctx, &auth, &set, "e").await;
    assert_eq!(e["position"], 3);
    ctx.cleanup().await;
}

#[tokio::test]
async fn reorder_is_atomic_permutation() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    let set = new_set(&ctx, &auth, "Ujian").await;
    for s in ["a", "b", "c", "d"] {
        add(&ctx, &auth, &set, s).await;
    }
    let mut new_order = ids(&detail(&ctx, &auth, &set).await);
    new_order.reverse();
    let (status, body) = reorder(&ctx, &auth, &set, &new_order).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        order(&body),
        [("d".into(), 1), ("c".into(), 2), ("b".into(), 3), ("a".into(), 4)]
    );
    assert_eq!(ids(&body), new_order);
    // Rotation (every position changes, each new position is held by another row).
    let rotated: Vec<String> = new_order[1..].iter().chain(&new_order[..1]).cloned().collect();
    let (status, body) = reorder(&ctx, &auth, &set, &rotated).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(ids(&body), rotated);
    assert_dense(&body);
    ctx.cleanup().await;
}

#[tokio::test]
async fn stale_reorder_is_conflict() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    let set = new_set(&ctx, &auth, "Ujian").await;
    let other = new_set(&ctx, &auth, "Lain").await;
    for s in ["a", "b", "c"] {
        add(&ctx, &auth, &set, s).await;
    }
    let (_, foreign) = add(&ctx, &auth, &other, "z").await;
    let current = ids(&detail(&ctx, &auth, &set).await);
    let foreign = foreign["id"].as_str().unwrap().to_owned();

    let missing = current[..2].to_vec();
    let mut extra = current.clone();
    extra.push(foreign.clone());
    let duplicate = vec![current[0].clone(), current[0].clone(), current[1].clone()];
    let swapped = vec![current[0].clone(), current[1].clone(), foreign];
    for bad in [missing, extra, duplicate, swapped] {
        let (status, body) = reorder(&ctx, &auth, &set, &bad).await;
        assert_eq!(status, StatusCode::CONFLICT, "{bad:?}: {body}");
        assert_eq!(body["detail"], "Urutan sudah berubah, muat ulang");
    }
    assert_eq!(ids(&detail(&ctx, &auth, &set).await), current, "unchanged");
    ctx.cleanup().await;
}

#[tokio::test]
async fn concurrent_appends_keep_dense_positions() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    let set = new_set(&ctx, &auth, "Ujian").await;
    let sentences: Vec<String> = (1..=20).map(|i| format!("s{i}")).collect();
    let results = join_all(sentences.iter().map(|s| add(&ctx, &auth, &set, s))).await;
    for (status, body) in &results {
        assert_eq!(*status, StatusCode::CREATED, "{body}");
    }
    let d = detail(&ctx, &auth, &set).await;
    assert_eq!(d["item_count"], 20);
    assert_dense(&d);
    ctx.cleanup().await;
}

#[tokio::test]
async fn reorder_racing_append_never_gaps() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    let set = new_set(&ctx, &auth, "Ujian").await;
    for s in ["a", "b", "c"] {
        add(&ctx, &auth, &set, s).await;
    }
    for round in 0..5 {
        let mut wanted = ids(&detail(&ctx, &auth, &set).await);
        wanted.reverse();
        let sentence = format!("n{round}");
        let ((reorder_status, _), (append_status, _)) = tokio::join!(
            reorder(&ctx, &auth, &set, &wanted),
            add(&ctx, &auth, &set, &sentence)
        );
        assert_eq!(append_status, StatusCode::CREATED);
        assert!(
            reorder_status == StatusCode::OK || reorder_status == StatusCode::CONFLICT,
            "{reorder_status}"
        );
        let d = detail(&ctx, &auth, &set).await;
        assert_dense(&d);
        let now = ids(&d);
        assert_eq!(now.len(), wanted.len() + 1);
        if reorder_status == StatusCode::OK {
            // The reorder ran first; the append landed after it.
            assert_eq!(now[..wanted.len()], wanted[..]);
        }
    }
    ctx.cleanup().await;
}

#[tokio::test]
async fn cross_org_exam_set_is_not_found() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth_a) = ctx.org_admin("Acme").await;
    let (_, auth_b) = ctx.org_admin("Beta").await;
    let (_, root) = ctx.platform_admin().await;
    let b_set = new_set(&ctx, &auth_b, "Milik B").await;
    let (_, b_item) = add(&ctx, &auth_b, &b_set, "rahasia").await;
    let b_item = b_item["id"].as_str().unwrap().to_owned();
    let global = new_set(&ctx, &root, "Global").await;
    let (status, g_item) = add(&ctx, &root, &global, "umum").await;
    assert_eq!(status, StatusCode::CREATED, "{g_item}");
    let g_item = g_item["id"].as_str().unwrap().to_owned();

    // Global sets are readable by org admins…
    let g = detail(&ctx, &auth_a, &global).await;
    assert_eq!(g["scope"], "global");
    assert_eq!(g["items"].as_array().unwrap().len(), 1);

    // …but neither B's nor global content is writable by org A (all 404).
    for (set, item) in [(&b_set, &b_item), (&global, &g_item)] {
        let calls: Vec<(Method, String, Option<Value>)> = vec![
            (
                Method::PATCH,
                format!("/v1/exam-sets/{set}"),
                Some(json!({"active": false})),
            ),
            (Method::DELETE, format!("/v1/exam-sets/{set}"), None),
            (
                Method::POST,
                format!("/v1/exam-sets/{set}/items"),
                Some(json!({"sentence": "x", "ipa": "x"})),
            ),
            (
                Method::PATCH,
                format!("/v1/exam-sets/{set}/items/{item}"),
                Some(json!({"sentence": "x"})),
            ),
            (Method::DELETE, format!("/v1/exam-sets/{set}/items/{item}"), None),
            (
                Method::PUT,
                format!("/v1/exam-sets/{set}/items/order"),
                Some(json!({"ids": [item]})),
            ),
        ];
        for (method, uri, body) in calls {
            let (status, _) = ctx.call(method.clone(), &uri, &auth_a, body).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
        }
    }
    let (status, _) = ctx
        .call(Method::GET, &format!("/v1/exam-sets/{b_set}"), &auth_a, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = ctx
        .call(Method::GET, &format!("/v1/exam-sets/{b_set}"), &root, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "platform manages global only");
    // An item id of another set is not found under this set.
    let a_set = new_set(&ctx, &auth_a, "Milik A").await;
    let (status, _) = ctx
        .call(
            Method::DELETE,
            &format!("/v1/exam-sets/{a_set}/items/{b_item}"),
            &auth_a,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(detail(&ctx, &auth_b, &b_set).await["item_count"], 1);
    ctx.cleanup().await;
}
