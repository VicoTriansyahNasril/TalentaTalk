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

/// Inserts one row per owner (global, `a`, `b`) into every materials table, as the owner role.
async fn seed_materials(ctx: &common::TestCtx, a: uuid::Uuid, b: uuid::Uuid) {
    for (i, org) in [None, Some(a), Some(b)].into_iter().enumerate() {
        sqlx::query(
            "INSERT INTO pronunciation_items (organization_id, kind, category, text, ipa)
             VALUES ($1, 'word', 'æ', $2, 'kæt')",
        )
        .bind(org)
        .bind(format!("cat{i}"))
        .execute(&ctx.owner)
        .await
        .unwrap();
        let set: uuid::Uuid = sqlx::query_scalar(
            "INSERT INTO exam_sets (organization_id, category, title) VALUES ($1, 'umum', 'Set') RETURNING id",
        )
        .bind(org)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
        // organization_id is copied from the set by a trigger.
        sqlx::query(
            "INSERT INTO exam_items (exam_set_id, sentence, ipa, position) VALUES ($1, 'Hi.', 'haɪ', 1)",
        )
        .bind(set)
        .execute(&ctx.owner)
        .await
        .unwrap();
        sqlx::query("INSERT INTO conversation_topics (organization_id, title, level) VALUES ($1, 'Rapat', 'beginner')")
            .bind(org)
            .execute(&ctx.owner)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO interview_questions (organization_id, question, position) VALUES ($1, 'Why?', 1)",
        )
        .bind(org)
        .execute(&ctx.owner)
        .await
        .unwrap();
    }
}

const MATERIAL_TABLES: [&str; 5] = [
    "pronunciation_items",
    "exam_sets",
    "exam_items",
    "conversation_topics",
    "interview_questions",
];

#[tokio::test]
async fn materials_rls_isolation() {
    let Some(ctx) = common::setup().await else { return };
    let a = ctx.create_org("Org A").await;
    let b = ctx.create_org("Org B").await;
    seed_materials(&ctx, a, b).await;

    // The exam item inherited its set's organization.
    let mismatched: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM exam_items i JOIN exam_sets s ON s.id = i.exam_set_id
         WHERE i.organization_id IS DISTINCT FROM s.organization_id",
    )
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    assert_eq!(mismatched, 0);

    for table in MATERIAL_TABLES {
        let mut tx = ctx.app.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.org_id', $1, true)")
            .bind(a.to_string())
            .execute(&mut *tx)
            .await
            .unwrap();
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(n, 2, "{table}: global + own org visible");
        let foreign: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE organization_id = $1"
        )))
        .bind(b)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert_eq!(foreign, 0, "{table}: other org hidden");
        let touched = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} SET updated_at = now() WHERE organization_id IS NULL OR organization_id = $1"
        )))
        .bind(b)
        .execute(&mut *tx)
        .await
        .unwrap();
        assert_eq!(
            touched.rows_affected(),
            0,
            "{table}: global/foreign rows not updatable"
        );
        let deleted = sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE organization_id IS DISTINCT FROM $1"
        )))
        .bind(a)
        .execute(&mut *tx)
        .await
        .unwrap();
        assert_eq!(
            deleted.rows_affected(),
            0,
            "{table}: global/foreign rows not deletable"
        );
        let own = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} SET updated_at = now() WHERE organization_id = $1"
        )))
        .bind(a)
        .execute(&mut *tx)
        .await
        .unwrap();
        assert_eq!(own.rows_affected(), 1, "{table}: own row updatable");
        tx.rollback().await.unwrap();
    }

    // Inserting into another organization or as global is rejected by WITH CHECK.
    for org in [Some(b), None] {
        let mut tx = ctx.app.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.org_id', $1, true)")
            .bind(a.to_string())
            .execute(&mut *tx)
            .await
            .unwrap();
        let err = sqlx::query(
            "INSERT INTO pronunciation_items (organization_id, kind, category, text, ipa)
             VALUES ($1, 'word', 'æ', 'bat', 'bæt')",
        )
        .bind(org)
        .execute(&mut *tx)
        .await
        .unwrap_err();
        assert!(err.to_string().contains("row-level security"), "{err}");
    }

    // An org admin cannot append an item to the global exam set (inherits NULL → rejected).
    let global_set: uuid::Uuid = sqlx::query_scalar("SELECT id FROM exam_sets WHERE organization_id IS NULL")
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = ctx.app.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.org_id', $1, true)")
        .bind(a.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    let err =
        sqlx::query("INSERT INTO exam_items (exam_set_id, sentence, ipa, position) VALUES ($1, 'x', 'x', 2)")
            .bind(global_set)
            .execute(&mut *tx)
            .await
            .unwrap_err();
    assert!(err.to_string().contains("row-level security"), "{err}");
    drop(tx);

    // The platform role sees and edits everything.
    for table in MATERIAL_TABLES {
        let mut tx = ctx.app.begin().await.unwrap();
        sqlx::query("SET LOCAL ROLE app_platform")
            .execute(&mut *tx)
            .await
            .unwrap();
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(n, 3, "{table}: platform sees all");
        let g = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} SET updated_at = now() WHERE organization_id IS NULL"
        )))
        .execute(&mut *tx)
        .await
        .unwrap();
        assert_eq!(g.rows_affected(), 1, "{table}: platform edits global");
        tx.rollback().await.unwrap();
    }
    ctx.cleanup().await;
}
