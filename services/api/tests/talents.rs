mod common;

use axum::http::{Method, StatusCode};
use common::{TestCtx, bearer};
use serde_json::{Value, json};
use uuid::Uuid;

const PW: &str = "rahasia-123";

async fn org_admin(ctx: &TestCtx, org_name: &str) -> (Uuid, String) {
    let org = ctx.create_org(org_name).await;
    let email = format!("admin@{}.test", org_name.to_lowercase());
    ctx.create_user(&email, PW, Some((org, "org_admin")), false).await;
    (org, bearer(&ctx.token(&email, PW).await))
}

async fn create_talent(ctx: &TestCtx, auth: &str, name: &str, email: &str) -> (StatusCode, Value) {
    let (status, _, body) = ctx
        .request(
            Method::POST,
            "/v1/talents",
            Some(json!({"name": name, "email": email, "password": PW})),
            &[("authorization", auth)],
        )
        .await;
    (status, body)
}

#[tokio::test]
async fn org_admin_crud_talent() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = org_admin(&ctx, "Acme").await;

    let (status, created) = create_talent(&ctx, &auth, " Budi Santoso ", "Budi@Acme.test").await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["name"], "Budi Santoso");
    assert_eq!(created["email"], "budi@acme.test");
    assert_eq!(created["active"], true);
    let id = created["id"].as_str().unwrap();

    let (status, _, detail) = ctx
        .request(
            Method::GET,
            &format!("/v1/talents/{id}"),
            None,
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(detail["baseline_score"].is_null());

    let (status, _, updated) = ctx
        .request(
            Method::PATCH,
            &format!("/v1/talents/{id}"),
            Some(json!({"name": "Budi S."})),
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["name"], "Budi S.");

    // The talent can log in, then gets locked out once deactivated.
    let rt = ctx.login("budi@acme.test", PW).await["refresh_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, _, _) = ctx
        .request(
            Method::POST,
            &format!("/v1/talents/{id}/deactivate"),
            None,
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = ctx
        .request(
            Method::POST,
            "/v1/auth/refresh",
            Some(json!({"refresh_token": rt})),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, _, detail) = ctx
        .request(
            Method::GET,
            &format!("/v1/talents/{id}"),
            None,
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(detail["active"], false);

    let (status, _, _) = ctx
        .request(
            Method::POST,
            &format!("/v1/talents/{id}/activate"),
            None,
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    ctx.login("budi@acme.test", PW).await;
    ctx.cleanup().await;
}

#[tokio::test]
async fn list_paginates_with_cursor() {
    let Some(ctx) = common::setup().await else { return };
    let (org, auth) = org_admin(&ctx, "Acme").await;
    for i in 0..25 {
        ctx.create_user(&format!("t{i:02}@acme.test"), PW, Some((org, "talent")), false)
            .await;
    }
    let mut seen = Vec::new();
    let mut cursor: Option<String> = None;
    let mut pages = 0;
    loop {
        let uri = match &cursor {
            Some(c) => format!("/v1/talents?limit=10&cursor={c}"),
            None => "/v1/talents?limit=10".into(),
        };
        let (status, _, page) = ctx
            .request(Method::GET, &uri, None, &[("authorization", &auth)])
            .await;
        assert_eq!(status, StatusCode::OK);
        pages += 1;
        for item in page["items"].as_array().unwrap() {
            seen.push(item["email"].as_str().unwrap().to_owned());
        }
        match page["next_cursor"].as_str() {
            Some(c) => cursor = Some(c.to_owned()),
            None => break,
        }
    }
    assert_eq!(pages, 3);
    assert_eq!(seen.len(), 25, "talents only, no org admin, no duplicates");
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 25);
    ctx.cleanup().await;
}

#[tokio::test]
async fn search_matches_name_or_email() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = org_admin(&ctx, "Acme").await;
    create_talent(&ctx, &auth, "Budi Santoso", "budi@acme.test").await;
    create_talent(&ctx, &auth, "Sari Dewi", "sari@acme.test").await;
    create_talent(&ctx, &auth, "Andi", "andi.budiman@acme.test").await;
    let (_, _, page) = ctx
        .request(
            Method::GET,
            "/v1/talents?q=BUDI",
            None,
            &[("authorization", &auth)],
        )
        .await;
    let mut emails: Vec<&str> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["email"].as_str().unwrap())
        .collect();
    emails.sort();
    assert_eq!(emails, ["andi.budiman@acme.test", "budi@acme.test"]);
    ctx.cleanup().await;
}

#[tokio::test]
async fn cross_org_talent_is_not_found() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth_a) = org_admin(&ctx, "Alpha").await;
    let (org_b, _) = org_admin(&ctx, "Beta").await;
    let other = ctx
        .create_user("t@beta.test", PW, Some((org_b, "talent")), false)
        .await;
    for (method, uri) in [
        (Method::GET, format!("/v1/talents/{other}")),
        (Method::PATCH, format!("/v1/talents/{other}")),
        (Method::POST, format!("/v1/talents/{other}/deactivate")),
    ] {
        let body = (method == Method::PATCH).then(|| json!({"name": "Hacked"}));
        let (status, _, _) = ctx
            .request(method, &uri, body, &[("authorization", &auth_a)])
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
    let (_, _, page) = ctx
        .request(Method::GET, "/v1/talents", None, &[("authorization", &auth_a)])
        .await;
    assert!(page["items"].as_array().unwrap().is_empty());
    ctx.cleanup().await;
}

#[tokio::test]
async fn talent_cannot_manage_talents() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Acme").await;
    ctx.create_user("budi@acme.test", PW, Some((org, "talent")), false)
        .await;
    let auth = bearer(&ctx.token("budi@acme.test", PW).await);
    let (status, _, _) = ctx
        .request(Method::GET, "/v1/talents", None, &[("authorization", &auth)])
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = create_talent(&ctx, &auth, "X", "x@acme.test").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    ctx.cleanup().await;
}

#[tokio::test]
async fn duplicate_email_is_409_and_invalid_input_is_422() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = org_admin(&ctx, "Acme").await;
    assert_eq!(
        create_talent(&ctx, &auth, "Budi", "budi@acme.test").await.0,
        StatusCode::CREATED
    );
    assert_eq!(
        create_talent(&ctx, &auth, "Budi 2", "BUDI@acme.test").await.0,
        StatusCode::CONFLICT
    );
    let (status, body) = create_talent(&ctx, &auth, "", "not-an-email").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let fields: Vec<&str> = body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["name", "email"]);
    ctx.cleanup().await;
}

#[tokio::test]
async fn other_org_email_is_generic_and_conflicts_are_rate_limited() {
    let Some(ctx) = common::setup().await else { return };
    let (_, auth) = org_admin(&ctx, "Acme").await;
    let other = ctx.create_org("Other").await;
    ctx.create_user("taken@other.test", PW, Some((other, "talent")), false)
        .await;

    let (status, body) = create_talent(&ctx, &auth, "Budi", "budi@acme.test").await;
    assert_eq!(status, StatusCode::CREATED);
    let id = body["id"].as_str().unwrap().to_owned();
    // Own organization: the admin may know, the message says so.
    let (status, body) = create_talent(&ctx, &auth, "Budi 2", "budi@acme.test").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["detail"], "Email sudah terdaftar di organisasi ini");
    // Keeping the own address is not a conflict.
    let patch = |email: &'static str| {
        let (ctx, auth, id) = (&ctx, auth.clone(), id.clone());
        async move {
            ctx.request(
                Method::PATCH,
                &format!("/v1/talents/{id}"),
                Some(json!({ "email": email })),
                &[("authorization", &auth)],
            )
            .await
        }
    };
    assert_eq!(patch("BUDI@acme.test").await.0, StatusCode::OK);

    // Another organization: generic, never names the organization.
    let (status, body) = create_talent(&ctx, &auth, "Taken", "taken@other.test").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["detail"], "Email tidak dapat dipakai");
    for _ in 1..10 {
        let (status, _, body) = patch("taken@other.test").await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["detail"], "Email tidak dapat dipakai");
    }
    let (status, headers, _) = patch("taken@other.test").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(headers.contains_key("retry-after"));
    // Other edits without an email are not blocked.
    let (status, _, _) = ctx
        .request(
            Method::PATCH,
            &format!("/v1/talents/{id}"),
            Some(json!({ "name": "Budi B." })),
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    ctx.cleanup().await;
}
