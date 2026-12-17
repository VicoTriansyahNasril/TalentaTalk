mod common;

use axum::http::{Method, StatusCode};
use common::bearer;
use serde_json::json;

const PW: &str = "rahasia-123";

#[tokio::test]
async fn platform_admin_creates_org_and_admin() {
    let Some(ctx) = common::setup().await else { return };
    ctx.create_user("root@platform.test", PW, None, true).await;
    let auth = bearer(&ctx.token("root@platform.test", PW).await);

    let (status, _, org) = ctx
        .request(
            Method::POST,
            "/v1/organizations",
            Some(json!({"name": "PT Talenta Nusantara", "slug": "talenta-nusantara"})),
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{org}");
    assert_eq!(org["slug"], "talenta-nusantara");
    let org_id = org["id"].as_str().unwrap();

    let (status, _, admin) = ctx
        .request(
            Method::POST,
            &format!("/v1/organizations/{org_id}/admins"),
            Some(json!({"name": "Sari", "email": "Sari@Nusantara.test", "password": PW})),
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{admin}");
    assert_eq!(admin["email"], "sari@nusantara.test");

    let (status, _, page) = ctx
        .request(
            Method::GET,
            "/v1/organizations",
            None,
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(page["items"][0]["talent_count"], 0);
    assert!(page["next_cursor"].is_null());

    let (status, _, updated) = ctx
        .request(
            Method::PATCH,
            &format!("/v1/organizations/{org_id}"),
            Some(json!({"name": "PT Talenta Nusantara Jaya"})),
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["name"], "PT Talenta Nusantara Jaya");
    ctx.cleanup().await;
}

#[tokio::test]
async fn org_admin_cannot_list_organizations() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Acme").await;
    ctx.create_user("admin@acme.test", PW, Some((org, "org_admin")), false)
        .await;
    let auth = bearer(&ctx.token("admin@acme.test", PW).await);
    let (status, _, _) = ctx
        .request(
            Method::GET,
            "/v1/organizations",
            None,
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = ctx
        .request(
            Method::POST,
            "/v1/organizations",
            Some(json!({"name": "Evil", "slug": "evil-org"})),
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    ctx.cleanup().await;
}

#[tokio::test]
async fn duplicate_slug_is_409_and_invalid_slug_is_422() {
    let Some(ctx) = common::setup().await else { return };
    ctx.create_user("root@platform.test", PW, None, true).await;
    let auth = bearer(&ctx.token("root@platform.test", PW).await);
    let headers = [("authorization", auth.as_str())];
    let create = |slug: &'static str| {
        ctx.request(
            Method::POST,
            "/v1/organizations",
            Some(json!({"name": "Org", "slug": slug})),
            &headers,
        )
    };
    assert_eq!(create("org-satu").await.0, StatusCode::CREATED);
    assert_eq!(create("org-satu").await.0, StatusCode::CONFLICT);
    let (status, _, body) = create("Bad Slug!").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["errors"][0]["field"], "slug");
    ctx.cleanup().await;
}

#[tokio::test]
async fn org_admin_created_can_login_into_that_org() {
    let Some(ctx) = common::setup().await else { return };
    ctx.create_user("root@platform.test", PW, None, true).await;
    let auth = bearer(&ctx.token("root@platform.test", PW).await);
    let (_, _, org) = ctx
        .request(
            Method::POST,
            "/v1/organizations",
            Some(json!({"name": "Acme", "slug": "acme"})),
            &[("authorization", &auth)],
        )
        .await;
    let org_id = org["id"].as_str().unwrap();
    ctx.request(
        Method::POST,
        &format!("/v1/organizations/{org_id}/admins"),
        Some(json!({"name": "Sari", "email": "sari@acme.test", "password": PW})),
        &[("authorization", &auth)],
    )
    .await;
    let login = ctx.login("sari@acme.test", PW).await;
    assert_eq!(login["user"]["role"], "org_admin");
    assert_eq!(login["user"]["organization"]["id"], org_id);
    ctx.cleanup().await;
}

#[tokio::test]
async fn platform_actions_are_audited() {
    let Some(ctx) = common::setup().await else { return };
    let root = ctx.create_user("root@platform.test", PW, None, true).await;
    let auth = bearer(&ctx.token("root@platform.test", PW).await);
    ctx.request(
        Method::POST,
        "/v1/organizations",
        Some(json!({"name": "Acme", "slug": "acme"})),
        &[("authorization", &auth)],
    )
    .await;
    let (action, actor): (String, uuid::Uuid) =
        sqlx::query_as("SELECT action, actor_user_id FROM audit_logs ORDER BY id DESC LIMIT 1")
            .fetch_one(&ctx.owner)
            .await
            .unwrap();
    assert_eq!(action, "organization.created");
    assert_eq!(actor, root);
    ctx.cleanup().await;
}

#[tokio::test]
async fn seed_command_is_idempotent_and_runs_as_runtime_role() {
    let Some(ctx) = common::setup().await else { return };
    let seed = || talentatalk_api::orgs::create_platform_admin(&ctx.app, "Root", "Root@Platform.test", PW);
    assert!(seed().await.unwrap());
    assert!(!seed().await.unwrap());
    let body = ctx.login("root@platform.test", PW).await;
    assert_eq!(body["user"]["role"], "platform_admin");
    ctx.cleanup().await;
}
