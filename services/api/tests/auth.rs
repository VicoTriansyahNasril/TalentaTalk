mod common;

use axum::http::{Method, StatusCode, header};
use common::bearer;
use serde_json::json;

const PW: &str = "rahasia-123";

#[tokio::test]
async fn login_returns_tokens_for_talent() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Acme").await;
    let id = ctx
        .create_user("budi@acme.test", PW, Some((org, "talent")), false)
        .await;

    let body = ctx.login("budi@acme.test", PW).await;
    assert_eq!(body["token_type"], "Bearer");
    assert_eq!(body["expires_in"], 900);
    assert!(body["refresh_token"].as_str().unwrap().len() >= 40);
    assert_eq!(body["user"]["id"], id.to_string());
    assert_eq!(body["user"]["role"], "talent");
    assert_eq!(body["user"]["organization"]["id"], org.to_string());
    assert_eq!(body["user"]["organization"]["name"], "Acme");
    ctx.cleanup().await;
}

#[tokio::test]
async fn login_is_case_insensitive() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Acme").await;
    ctx.create_user("budi@acme.test", PW, Some((org, "talent")), false)
        .await;
    let body = ctx.login("  Budi@ACME.test ", PW).await;
    assert_eq!(body["user"]["email"], "budi@acme.test");
    ctx.cleanup().await;
}

#[tokio::test]
async fn wrong_password_is_401_generic() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Acme").await;
    ctx.create_user("budi@acme.test", PW, Some((org, "talent")), false)
        .await;
    for email in ["budi@acme.test", "nobody@acme.test"] {
        let (status, headers, body) = ctx
            .request(
                Method::POST,
                "/v1/auth/login",
                Some(json!({"email": email, "password": "salah-salah"})),
                &[],
            )
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(headers[header::CONTENT_TYPE], "application/problem+json");
        assert_eq!(body["title"], "Unauthorized");
        assert!(
            body.get("detail").is_none(),
            "must not reveal which part was wrong"
        );
    }
    ctx.cleanup().await;
}

#[tokio::test]
async fn web_login_sets_httponly_cookie_and_omits_body_token() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Acme").await;
    ctx.create_user("admin@acme.test", PW, Some((org, "org_admin")), false)
        .await;
    let (status, headers, body) = ctx
        .request(
            Method::POST,
            "/v1/auth/login",
            Some(json!({"email": "admin@acme.test", "password": PW})),
            &[("x-client", "web")],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.get("refresh_token").is_none_or(|v| v.is_null()));
    let cookie = headers[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.starts_with("tt_refresh="), "{cookie}");
    for attr in ["HttpOnly", "Secure", "SameSite=Strict", "Path=/v1/auth"] {
        assert!(cookie.contains(attr), "missing {attr} in {cookie}");
    }

    // The cookie alone refreshes a web session.
    let token = cookie.split(';').next().unwrap();
    let (status, headers, body) = ctx
        .request(
            Method::POST,
            "/v1/auth/refresh",
            None,
            &[("x-client", "web"), ("cookie", token)],
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        headers[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .starts_with("tt_refresh=")
    );
    assert_eq!(body["user"]["role"], "org_admin");
    ctx.cleanup().await;
}

#[tokio::test]
async fn refresh_rotates_token() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Acme").await;
    ctx.create_user("budi@acme.test", PW, Some((org, "talent")), false)
        .await;
    let first = ctx.login("budi@acme.test", PW).await;
    let rt1 = first["refresh_token"].as_str().unwrap();

    let (status, _, second) = ctx
        .request(
            Method::POST,
            "/v1/auth/refresh",
            Some(json!({"refresh_token": rt1})),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let rt2 = second["refresh_token"].as_str().unwrap();
    assert_ne!(rt1, rt2);
    let (status, _, me) = ctx
        .request(
            Method::GET,
            "/v1/me",
            None,
            &[("authorization", &bearer(second["access_token"].as_str().unwrap()))],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["email"], "budi@acme.test");
    ctx.cleanup().await;
}

#[tokio::test]
async fn reusing_rotated_token_revokes_family() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Acme").await;
    ctx.create_user("budi@acme.test", PW, Some((org, "talent")), false)
        .await;
    let rt1 = ctx.login("budi@acme.test", PW).await["refresh_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let (_, _, second) = ctx
        .request(
            Method::POST,
            "/v1/auth/refresh",
            Some(json!({"refresh_token": rt1})),
            &[],
        )
        .await;
    let rt2 = second["refresh_token"].as_str().unwrap().to_owned();

    // An attacker replays the stolen, already-rotated token.
    let (status, _, _) = ctx
        .request(
            Method::POST,
            "/v1/auth/refresh",
            Some(json!({"refresh_token": rt1})),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // The legitimate newest token is now revoked as well.
    let (status, _, _) = ctx
        .request(
            Method::POST,
            "/v1/auth/refresh",
            Some(json!({"refresh_token": rt2})),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    ctx.cleanup().await;
}

#[tokio::test]
async fn logout_revokes_family() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Acme").await;
    ctx.create_user("budi@acme.test", PW, Some((org, "talent")), false)
        .await;
    let rt = ctx.login("budi@acme.test", PW).await["refresh_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, _, _) = ctx
        .request(
            Method::POST,
            "/v1/auth/logout",
            Some(json!({"refresh_token": rt})),
            &[],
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
    // Idempotent.
    let (status, _, _) = ctx
        .request(
            Method::POST,
            "/v1/auth/logout",
            Some(json!({"refresh_token": rt})),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    ctx.cleanup().await;
}

#[tokio::test]
async fn me_requires_bearer() {
    let Some(ctx) = common::setup().await else { return };
    let (status, _, _) = ctx.request(Method::GET, "/v1/me", None, &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = ctx
        .request(
            Method::GET,
            "/v1/me",
            None,
            &[("authorization", "Bearer not-a-jwt")],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    ctx.cleanup().await;
}

#[tokio::test]
async fn change_password_revokes_sessions() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Acme").await;
    ctx.create_user("budi@acme.test", PW, Some((org, "talent")), false)
        .await;
    let login = ctx.login("budi@acme.test", PW).await;
    let auth = bearer(login["access_token"].as_str().unwrap());

    let (status, _, body) = ctx
        .request(
            Method::PUT,
            "/v1/me/password",
            Some(json!({"current_password": "keliru-123", "new_password": "baru-sekali-123"})),
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["errors"][0]["field"], "current_password");

    let (status, _, _) = ctx
        .request(
            Method::PUT,
            "/v1/me/password",
            Some(json!({"current_password": PW, "new_password": "baru-sekali-123"})),
            &[("authorization", &auth)],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = ctx
        .request(
            Method::POST,
            "/v1/auth/refresh",
            Some(json!({"refresh_token": login["refresh_token"]})),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    ctx.login("budi@acme.test", "baru-sekali-123").await;
    ctx.cleanup().await;
}

#[tokio::test]
async fn rate_limit_after_five_failures() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Acme").await;
    ctx.create_user("budi@acme.test", PW, Some((org, "talent")), false)
        .await;
    for _ in 0..5 {
        let (status, _, _) = ctx
            .request(
                Method::POST,
                "/v1/auth/login",
                Some(json!({"email": "budi@acme.test", "password": "salah-salah"})),
                &[],
            )
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    // Even the right password is refused while limited.
    let (status, headers, _) = ctx
        .request(
            Method::POST,
            "/v1/auth/login",
            Some(json!({"email": "budi@acme.test", "password": PW})),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let retry: u64 = headers[header::RETRY_AFTER].to_str().unwrap().parse().unwrap();
    assert!(retry > 0 && retry <= 900);
    ctx.cleanup().await;
}

#[tokio::test]
async fn deactivated_talent_cannot_login_or_refresh() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Acme").await;
    let id = ctx
        .create_user("budi@acme.test", PW, Some((org, "talent")), false)
        .await;
    let rt = ctx.login("budi@acme.test", PW).await["refresh_token"]
        .as_str()
        .unwrap()
        .to_owned();
    sqlx::query("UPDATE org_memberships SET disabled_at = now() WHERE user_id = $1")
        .bind(id)
        .execute(&ctx.owner)
        .await
        .unwrap();
    let (status, _, _) = ctx
        .request(
            Method::POST,
            "/v1/auth/refresh",
            Some(json!({"refresh_token": rt})),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = ctx
        .request(
            Method::POST,
            "/v1/auth/login",
            Some(json!({"email": "budi@acme.test", "password": PW})),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    ctx.cleanup().await;
}

#[tokio::test]
async fn platform_admin_logs_in_without_organization() {
    let Some(ctx) = common::setup().await else { return };
    ctx.create_user("root@platform.test", PW, None, true).await;
    let body = ctx.login("root@platform.test", PW).await;
    assert_eq!(body["user"]["role"], "platform_admin");
    assert!(body["user"]["organization"].is_null());
    ctx.cleanup().await;
}

#[tokio::test]
async fn rate_limiter_counts_concurrent_hits_on_one_connection() {
    let Some(ctx) = common::setup().await else { return };
    let hits = (0..300).map(|_| talentatalk_api::auth::rate_limit::hit(&ctx.state, "burst", "u", 300, 60));
    let results = futures::future::join_all(hits).await;
    assert!(results.iter().all(Result::is_ok));
    // The 301st is refused: no hit was lost (a lost hit would mean the limiter failed open).
    assert!(
        talentatalk_api::auth::rate_limit::hit(&ctx.state, "burst", "u", 300, 60)
            .await
            .is_err()
    );
    ctx.cleanup().await;
}
