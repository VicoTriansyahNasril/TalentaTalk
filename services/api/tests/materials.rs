//! Pronunciation item management: ownership (global vs organization), validation, audit.
mod common;

use axum::http::{Method, StatusCode};
use common::TestCtx;
use serde_json::{Value, json};
use uuid::Uuid;

/// (organization_id, actor_user_id, action, target_id)
type AuditRow = (Option<Uuid>, Option<Uuid>, String, Option<Uuid>);

fn item(kind: &str, category: &str, text: &str, ipa: &str) -> Value {
    json!({ "kind": kind, "category": category, "text": text, "ipa": ipa })
}

async fn create(ctx: &TestCtx, auth: &str, body: Value) -> (StatusCode, Value) {
    ctx.call(Method::POST, "/v1/pronunciation-items", auth, Some(body))
        .await
}

async fn list(ctx: &TestCtx, auth: &str, query: &str) -> Vec<Value> {
    let (status, body) = ctx
        .call(
            Method::GET,
            &format!("/v1/pronunciation-items?{query}"),
            auth,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["items"].as_array().unwrap().clone()
}

fn texts(items: &[Value]) -> Vec<&str> {
    let mut t: Vec<&str> = items.iter().map(|i| i["text"].as_str().unwrap()).collect();
    t.sort_unstable();
    t
}

#[tokio::test]
async fn org_admin_crud_pronunciation_item() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;

    let (status, created) = create(
        &ctx,
        &auth,
        json!({"kind": "word", "category": " æ ", "text": " cat ", "ipa": " kæt ", "meaning": "kucing",
               "definition": "", "difficulty": "easy"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["text"], "cat");
    assert_eq!(created["ipa"], "kæt");
    assert_eq!(created["category"], "æ");
    assert_eq!(created["scope"], "organization");
    assert_eq!(created["difficulty"], "easy");
    assert!(created["definition"].is_null());
    let id = created["id"].as_str().unwrap();

    let (status, got) = ctx
        .call(Method::GET, &format!("/v1/pronunciation-items/{id}"), &auth, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got["meaning"], "kucing");

    let (status, updated) = ctx
        .call(
            Method::PATCH,
            &format!("/v1/pronunciation-items/{id}"),
            &auth,
            Some(json!({"meaning": "", "difficulty": "hard", "ipa": "kæːt"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert!(updated["meaning"].is_null(), "empty string clears");
    assert_eq!(updated["difficulty"], "hard");
    assert_eq!(updated["ipa"], "kæːt");
    assert_eq!(updated["text"], "cat");

    let (status, _) = ctx
        .call(
            Method::DELETE,
            &format!("/v1/pronunciation-items/{id}"),
            &auth,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = ctx
        .call(Method::GET, &format!("/v1/pronunciation-items/{id}"), &auth, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    ctx.cleanup().await;
}

#[tokio::test]
async fn list_filters_by_kind_category_and_scope() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    let (_, root) = ctx.platform_admin().await;
    for (k, c, t) in [
        ("word", "æ", "cat"),
        ("word", "i-ɪ", "ship"),
        ("phoneme", "æ", "æ"),
    ] {
        assert_eq!(
            create(&ctx, &auth, item(k, c, t, "x")).await.0,
            StatusCode::CREATED
        );
    }
    assert_eq!(
        create(&ctx, &root, item("word", "æ", "bat", "bæt")).await.0,
        StatusCode::CREATED
    );

    assert_eq!(texts(&list(&ctx, &auth, "").await), ["bat", "cat", "ship", "æ"]);
    assert_eq!(
        texts(&list(&ctx, &auth, "kind=word").await),
        ["bat", "cat", "ship"]
    );
    assert_eq!(
        texts(&list(&ctx, &auth, "kind=word&category=%C3%A6").await),
        ["bat", "cat"]
    );
    assert_eq!(
        texts(&list(&ctx, &auth, "scope=organization").await),
        ["cat", "ship", "æ"]
    );
    assert_eq!(texts(&list(&ctx, &auth, "scope=global").await), ["bat"]);
    assert_eq!(texts(&list(&ctx, &auth, "q=SHI").await), ["ship"]);
    // Platform admins manage global content only.
    assert_eq!(texts(&list(&ctx, &root, "").await), ["bat"]);

    // Cursor pagination, newest first.
    let first = list(&ctx, &auth, "limit=3").await;
    assert_eq!(first.len(), 3);
    let (_, page) = ctx
        .call(Method::GET, "/v1/pronunciation-items?limit=3", &auth, None)
        .await;
    let cursor = page["next_cursor"].as_str().unwrap();
    let rest = list(&ctx, &auth, &format!("limit=3&cursor={cursor}")).await;
    assert_eq!(rest.len(), 1);
    ctx.cleanup().await;
}

#[tokio::test]
async fn validation_requires_ipa_and_known_kind() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    let (status, body) = create(&ctx, &auth, item("word", "", "cat", "  ")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let fields: Vec<&str> = body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["category", "ipa"]);
    let (status, _) = create(&ctx, &auth, item("paragraph", "æ", "cat", "kæt")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    ctx.cleanup().await;
}

#[tokio::test]
async fn duplicate_text_is_409() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = ctx.org_admin("Acme").await;
    let (_, root) = ctx.platform_admin().await;
    assert_eq!(
        create(&ctx, &auth, item("word", "æ", "Cat", "kæt")).await.0,
        StatusCode::CREATED
    );
    let (status, body) = create(&ctx, &auth, item("word", "æ", "cat ", "kæt")).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    // Same text as another kind, or as global content, is fine.
    assert_eq!(
        create(&ctx, &auth, item("sentence", "æ", "cat", "kæt")).await.0,
        StatusCode::CREATED
    );
    assert_eq!(
        create(&ctx, &root, item("word", "æ", "cat", "kæt")).await.0,
        StatusCode::CREATED
    );
    // Renaming onto an existing text conflicts too.
    let (_, dog) = create(&ctx, &auth, item("word", "ɒ", "dog", "dɒg")).await;
    let (status, _) = ctx
        .call(
            Method::PATCH,
            &format!("/v1/pronunciation-items/{}", dog["id"].as_str().unwrap()),
            &auth,
            Some(json!({"text": "CAT"})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    ctx.cleanup().await;
}

#[tokio::test]
async fn global_items_visible_to_all_orgs_writable_only_by_platform() {
    let Some(ctx) = common::setup().await else { return };
    let (_, root) = ctx.platform_admin().await;
    let (org_a, auth_a) = ctx.org_admin("Acme").await;
    let (_, auth_b) = ctx.org_admin("Beta").await;
    let talent = ctx.talent(org_a, "t@acme.test").await;
    let (status, global) = create(&ctx, &root, item("word", "æ", "bat", "bæt")).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(global["scope"], "global");
    let id = global["id"].as_str().unwrap();

    for auth in [&auth_a, &auth_b] {
        let (status, got) = ctx
            .call(Method::GET, &format!("/v1/pronunciation-items/{id}"), auth, None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(got["scope"], "global");
        let (status, _) = ctx
            .call(
                Method::PATCH,
                &format!("/v1/pronunciation-items/{id}"),
                auth,
                Some(json!({"text": "hacked"})),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = ctx
            .call(
                Method::DELETE,
                &format!("/v1/pronunciation-items/{id}"),
                auth,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _) = ctx
        .call(
            Method::GET,
            &format!("/v1/pronunciation-items/{id}"),
            &talent,
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "talents use the catalog, not admin endpoints"
    );

    let (status, updated) = ctx
        .call(
            Method::PATCH,
            &format!("/v1/pronunciation-items/{id}"),
            &root,
            Some(json!({"meaning": "kelelawar"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["meaning"], "kelelawar");
    ctx.cleanup().await;
}

#[tokio::test]
async fn cross_org_and_global_writes_are_not_found() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth_a) = ctx.org_admin("Acme").await;
    let (_, auth_b) = ctx.org_admin("Beta").await;
    let (_, root) = ctx.platform_admin().await;
    let (_, b_item) = create(&ctx, &auth_b, item("word", "æ", "cat", "kæt")).await;
    let id = b_item["id"].as_str().unwrap();
    let uri = format!("/v1/pronunciation-items/{id}");
    for (method, body) in [
        (Method::GET, None),
        (Method::PATCH, Some(json!({"text": "x"}))),
        (Method::DELETE, None),
    ] {
        let (status, _) = ctx.call(method.clone(), &uri, &auth_a, body.clone()).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "org A {method}");
        // The platform admin manages global content only; org rows are not theirs.
        let (status, _) = ctx.call(method.clone(), &uri, &root, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "platform {method}");
    }
    let (status, _) = ctx
        .call(
            Method::GET,
            &format!("/v1/pronunciation-items/{}", Uuid::now_v7()),
            &auth_a,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(list(&ctx, &auth_a, "").await.is_empty());
    ctx.cleanup().await;
}

#[tokio::test]
async fn talent_cannot_manage_materials() {
    let Some(ctx) = common::setup().await else { return };
    let (org, _) = ctx.org_admin("Acme").await;
    let talent = ctx.talent(org, "t@acme.test").await;
    let (status, _) = create(&ctx, &talent, item("word", "æ", "cat", "kæt")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = ctx
        .call(Method::GET, "/v1/pronunciation-items", &talent, None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    ctx.cleanup().await;
}

#[tokio::test]
async fn platform_material_writes_are_audited() {
    let Some(ctx) = common::setup().await else { return };
    let (root_id, root) = ctx.platform_admin().await;
    let (org, auth) = ctx.org_admin("Acme").await;
    let (_, g) = create(&ctx, &root, item("word", "æ", "bat", "bæt")).await;
    let gid: Uuid = g["id"].as_str().unwrap().parse().unwrap();
    ctx.call(
        Method::PATCH,
        &format!("/v1/pronunciation-items/{gid}"),
        &root,
        Some(json!({"meaning": "x"})),
    )
    .await;
    ctx.call(
        Method::DELETE,
        &format!("/v1/pronunciation-items/{gid}"),
        &root,
        None,
    )
    .await;
    let (_, o) = create(&ctx, &auth, item("word", "æ", "cat", "kæt")).await;
    let oid: Uuid = o["id"].as_str().unwrap().parse().unwrap();

    let rows: Vec<AuditRow> = sqlx::query_as(
        "SELECT organization_id, actor_user_id, action, target_id FROM audit_logs
         WHERE target_type = 'pronunciation_item' ORDER BY id",
    )
    .fetch_all(&ctx.owner)
    .await
    .unwrap();
    let actions: Vec<&str> = rows.iter().map(|r| r.2.as_str()).collect();
    assert_eq!(
        actions,
        [
            "pronunciation_item.created",
            "pronunciation_item.updated",
            "pronunciation_item.deleted",
            "pronunciation_item.created"
        ]
    );
    assert!(
        rows[..3]
            .iter()
            .all(|r| r.0.is_none() && r.1 == Some(root_id) && r.3 == Some(gid))
    );
    assert_eq!(rows[3].0, Some(org));
    assert_eq!(rows[3].3, Some(oid));
    ctx.cleanup().await;
}
