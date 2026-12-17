//! `seed-default-placement`: one global placement set, created once.

mod common;

use axum::http::{Method, StatusCode};
use talentatalk_api::assessment::default_set;

#[tokio::test]
async fn seeding_creates_one_global_placement_set() {
    let Some(ctx) = common::setup().await else { return };
    let org = ctx.create_org("Org A").await;
    let talent = ctx.talent(org, "t@a.test").await;
    let (_, body) = ctx.call(Method::GET, "/v1/placement", &talent, None).await;
    assert_eq!(body["available"], false);

    let id = default_set::seed(&ctx.app).await.unwrap().expect("created");
    assert!(
        default_set::seed(&ctx.app).await.unwrap().is_none(),
        "second run creates nothing"
    );
    assert_eq!(
        ctx.count("SELECT count(*) FROM exam_sets WHERE organization_id IS NULL")
            .await,
        1
    );
    assert_eq!(
        ctx.count(&format!(
            "SELECT count(*) FROM exam_items WHERE exam_set_id = '{id}'"
        ))
        .await,
        10
    );
    assert_eq!(
        ctx.count("SELECT count(*) FROM audit_logs WHERE action = 'exam_set.seed_default_placement'")
            .await,
        1
    );

    let (_, body) = ctx.call(Method::GET, "/v1/placement", &talent, None).await;
    assert_eq!(body["available"], true);
    let (status, body) = ctx.call(Method::POST, "/v1/placement/start", &talent, None).await;
    assert!(
        status == StatusCode::CREATED || status == StatusCode::OK,
        "{status} {body}"
    );
    assert_eq!(body["item_count"], 10);
    assert_eq!(body["title"], default_set::TITLE);
    ctx.cleanup().await;
}

#[tokio::test]
async fn seeding_respects_an_existing_global_set() {
    let Some(ctx) = common::setup().await else { return };
    sqlx::query("INSERT INTO exam_sets (organization_id, category, title, active) VALUES (NULL, 'Pre-Test', 'Lama', false)")
        .execute(&ctx.owner)
        .await
        .unwrap();
    assert!(default_set::seed(&ctx.app).await.unwrap().is_none());
    assert_eq!(ctx.count("SELECT count(*) FROM exam_sets").await, 1);
    ctx.cleanup().await;
}
