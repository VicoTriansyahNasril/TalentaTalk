mod common;

use sqlx::Row;

#[tokio::test]
async fn app_role_sees_only_its_org() {
    let Some(ctx) = common::setup().await else { return };
    let a = ctx.create_org("Org A").await;
    let b = ctx.create_org("Org B").await;
    ctx.create_user("ta@a.test", "password-a", Some((a, "talent")), false)
        .await;
    ctx.create_user("tb@b.test", "password-b", Some((b, "talent")), false)
        .await;

    let count = |sql: &'static str| sql;
    let mut tx = ctx.app.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.org_id', $1, true)")
        .bind(a.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    for table in ["org_memberships", "users", "organizations"] {
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(n, 1, "{table} visible rows for org A");
    }
    tx.rollback().await.unwrap();

    // No context: nothing visible.
    let mut tx = ctx.app.begin().await.unwrap();
    for table in ["org_memberships", "users", "organizations"] {
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(n, 0, "{table} without context");
    }
    // Explicit platform path sees everything.
    sqlx::query(count("SET LOCAL ROLE app_platform"))
        .execute(&mut *tx)
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM org_memberships")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(n, 2);
    tx.rollback().await.unwrap();

    // Writing into another organization is rejected by WITH CHECK.
    let mut tx = ctx.app.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.org_id', $1, true)")
        .bind(a.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    let user_b: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users LIMIT 1")
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let err =
        sqlx::query("INSERT INTO org_memberships (organization_id, user_id, role) VALUES ($1, $2, 'talent')")
            .bind(b)
            .bind(user_b)
            .execute(&mut *tx)
            .await
            .unwrap_err();
    assert!(err.to_string().contains("row-level security"), "{err}");
    drop(tx);
    ctx.cleanup().await;
}

#[tokio::test]
async fn app_role_is_not_owner_and_cannot_bypass() {
    let Some(ctx) = common::setup().await else { return };
    let row = sqlx::query("SELECT rolbypassrls, rolsuper FROM pg_roles WHERE rolname = current_user")
        .fetch_one(&ctx.app)
        .await
        .unwrap();
    assert!(!row.get::<bool, _>("rolbypassrls"));
    assert!(!row.get::<bool, _>("rolsuper"));
    let err = sqlx::query("ALTER TABLE users DISABLE ROW LEVEL SECURITY")
        .execute(&ctx.app)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("must be owner"), "{err}");
    // Migration bookkeeping is not readable by the runtime role.
    assert!(
        sqlx::query("SELECT 1 FROM _sqlx_migrations")
            .execute(&ctx.app)
            .await
            .is_err()
    );
    ctx.cleanup().await;
}
