mod common;

use sqlx::{Acquire, Row};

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

/// Inserts (as owner) one attempt with audio for `user` in `org`; returns the attempt id.
async fn seed_attempt(ctx: &common::TestCtx, org: uuid::Uuid, user: uuid::Uuid) -> uuid::Uuid {
    let id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO pronunciation_attempts
           (organization_id, user_id, kind, target_text, target_ipa, duration_ms)
         VALUES ($1, $2, 'word', 'think', 'θɪŋk', 900) RETURNING id",
    )
    .bind(org)
    .bind(user)
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO pronunciation_audio (attempt_id, organization_id, user_id, mime_type, data)
         VALUES ($1, $2, $3, 'audio/wav', '\\x00'::bytea)",
    )
    .bind(id)
    .bind(org)
    .bind(user)
    .execute(&ctx.owner)
    .await
    .unwrap();
    id
}

async fn as_user(
    ctx: &common::TestCtx,
    org: uuid::Uuid,
    user: uuid::Uuid,
) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut tx = ctx.app.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.org_id', $1, true), set_config('app.user_id', $2, true)")
        .bind(org.to_string())
        .bind(user.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    tx
}

#[tokio::test]
async fn attempts_rls_isolation() {
    let Some(ctx) = common::setup().await else { return };
    let a = ctx.create_org("Org A").await;
    let b = ctx.create_org("Org B").await;
    let t1 = ctx
        .create_user("t1@a.test", "password-1", Some((a, "talent")), false)
        .await;
    let t2 = ctx
        .create_user("t2@a.test", "password-2", Some((a, "talent")), false)
        .await;
    let t3 = ctx
        .create_user("t3@b.test", "password-3", Some((b, "talent")), false)
        .await;
    seed_attempt(&ctx, a, t1).await;
    let other = seed_attempt(&ctx, a, t2).await;
    seed_attempt(&ctx, b, t3).await;

    let mut tx = as_user(&ctx, a, t1).await;
    for table in ["pronunciation_attempts", "pronunciation_audio"] {
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(n, 1, "{table} visible rows for t1");
    }
    let updated = sqlx::query("UPDATE pronunciation_attempts SET status = 'failed' WHERE id = $1")
        .bind(other)
        .execute(&mut *tx)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(updated, 0);
    for (org, user) in [(a, t2), (b, t1)] {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query(
            "INSERT INTO pronunciation_attempts
               (organization_id, user_id, kind, target_text, target_ipa, duration_ms)
             VALUES ($1, $2, 'word', 'x', 'x', 500)",
        )
        .bind(org)
        .bind(user)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert!(err.to_string().contains("row-level security"), "{err}");
        sp.rollback().await.unwrap();
    }
    tx.rollback().await.unwrap();

    // No context: nothing visible.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM pronunciation_attempts")
        .fetch_one(&ctx.app)
        .await
        .unwrap();
    assert_eq!(n, 0);
    ctx.cleanup().await;
}

#[tokio::test]
async fn claim_jobs_claims_each_job_once_and_reclaims_expired_leases() {
    let Some(ctx) = common::setup().await else { return };
    let a = ctx.create_org("Org A").await;
    for _ in 0..6 {
        sqlx::query("INSERT INTO jobs (organization_id, kind) VALUES ($1, 'test')")
            .bind(a)
            .execute(&ctx.owner)
            .await
            .unwrap();
    }
    // Two concurrent claimers (runtime role, no org context) split the queue.
    let claim = |n: i32| {
        let pool = ctx.app.clone();
        async move {
            sqlx::query_scalar::<_, uuid::Uuid>("SELECT id FROM claim_jobs($1, 60)")
                .bind(n)
                .fetch_all(&pool)
                .await
                .unwrap()
        }
    };
    let (x, y) = tokio::join!(claim(4), claim(4));
    let mut all: Vec<uuid::Uuid> = x.into_iter().chain(y).collect();
    assert_eq!(all.len(), 6);
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 6, "a job was claimed twice");
    assert!(claim(10).await.is_empty(), "leased jobs must not be reclaimed");

    // Expire one lease: it is claimed again and its attempt counter grows.
    sqlx::query("UPDATE jobs SET locked_until = now() - interval '1 second' WHERE id = $1")
        .bind(all[0])
        .execute(&ctx.owner)
        .await
        .unwrap();
    let again: Vec<(uuid::Uuid, i32)> = sqlx::query_as("SELECT id, attempts FROM claim_jobs(10, 60)")
        .fetch_all(&ctx.app)
        .await
        .unwrap();
    assert_eq!(again, vec![(all[0], 2)]);
    ctx.cleanup().await;
}

/// Owner-seeded exam session with one answer and a completed placement for `user`.
async fn seed_exam(ctx: &common::TestCtx, org: uuid::Uuid, user: uuid::Uuid) -> uuid::Uuid {
    let session: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO exam_sessions (organization_id, user_id, purpose, title, category, status,
                                    item_count, score, level, finished_at, completed_at)
         VALUES ($1, $2, 'placement', 'Pre-test', 'placement', 'completed', 1, 80, 'advanced', now(), now())
         RETURNING id",
    )
    .bind(org)
    .bind(user)
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO exam_answers (session_id, organization_id, user_id, position, sentence, ipa)
         VALUES ($1, $2, $3, 1, 'Hello there', 'həˈloʊ ðɛr')",
    )
    .bind(session)
    .bind(org)
    .bind(user)
    .execute(&ctx.owner)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO placement_tests (organization_id, user_id, session_id, status, score, level)
         VALUES ($1, $2, $3, 'completed', 80, 'advanced')",
    )
    .bind(org)
    .bind(user)
    .bind(session)
    .execute(&ctx.owner)
    .await
    .unwrap();
    session
}

#[tokio::test]
async fn exam_rls_isolation() {
    let Some(ctx) = common::setup().await else { return };
    let a = ctx.create_org("Org A").await;
    let b = ctx.create_org("Org B").await;
    let t1 = ctx
        .create_user("t1@a.test", "password-1", Some((a, "talent")), false)
        .await;
    let t2 = ctx
        .create_user("t2@a.test", "password-2", Some((a, "talent")), false)
        .await;
    let t3 = ctx
        .create_user("t3@b.test", "password-3", Some((b, "talent")), false)
        .await;
    seed_exam(&ctx, a, t1).await;
    let other = seed_exam(&ctx, a, t2).await;
    seed_exam(&ctx, b, t3).await;

    let mut tx = as_user(&ctx, a, t1).await;
    for table in ["exam_sessions", "exam_answers", "placement_tests"] {
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(n, 1, "{table} visible rows for t1");
    }
    let updated = sqlx::query("UPDATE exam_sessions SET score = 0 WHERE id = $1")
        .bind(other)
        .execute(&mut *tx)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(updated, 0);
    for (org, user) in [(a, t2), (b, t1)] {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query(
            "INSERT INTO exam_sessions (organization_id, user_id, purpose, title, category, item_count)
             VALUES ($1, $2, 'exam', 'x', 'x', 1)",
        )
        .bind(org)
        .bind(user)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert!(err.to_string().contains("row-level security"), "{err}");
        sp.rollback().await.unwrap();

        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query(
            "INSERT INTO placement_tests (organization_id, user_id, status, level)
             VALUES ($1, $2, 'skipped', 'beginner')",
        )
        .bind(org)
        .bind(user)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert!(err.to_string().contains("row-level security"), "{err}");
        sp.rollback().await.unwrap();
    }
    // Answers for someone else's session are rejected too.
    let mut sp = tx.begin().await.unwrap();
    let err = sqlx::query(
        "INSERT INTO exam_answers (session_id, organization_id, user_id, position, sentence, ipa)
         VALUES ($1, $2, $3, 2, 'x', 'x')",
    )
    .bind(other)
    .bind(a)
    .bind(t2)
    .execute(&mut *sp)
    .await
    .unwrap_err();
    assert!(err.to_string().contains("row-level security"), "{err}");
    sp.rollback().await.unwrap();
    tx.rollback().await.unwrap();

    // No context: nothing visible.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM exam_sessions")
        .fetch_one(&ctx.app)
        .await
        .unwrap();
    assert_eq!(n, 0);
    ctx.cleanup().await;
}

async fn seed_conversation(ctx: &common::TestCtx, org: uuid::Uuid, user: uuid::Uuid) -> uuid::Uuid {
    let session: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO conversation_sessions (organization_id, user_id, kind, title)
         VALUES ($1, $2, 'conversation', 'Remote work') RETURNING id",
    )
    .bind(org)
    .bind(user)
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    let turn: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO conversation_turns (session_id, organization_id, user_id, seq, role, input, status, text)
         VALUES ($1, $2, $3, 1, 'user', 'audio', 'queued', '') RETURNING id",
    )
    .bind(session)
    .bind(org)
    .bind(user)
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO conversation_audio (turn_id, organization_id, user_id, mime_type, data)
         VALUES ($1, $2, $3, 'audio/wav', '\\x00'::bytea)",
    )
    .bind(turn)
    .bind(org)
    .bind(user)
    .execute(&ctx.owner)
    .await
    .unwrap();
    session
}

#[tokio::test]
async fn conversation_rls_isolation() {
    let Some(ctx) = common::setup().await else { return };
    let a = ctx.create_org("Org A").await;
    let b = ctx.create_org("Org B").await;
    let t1 = ctx
        .create_user("t1@a.test", "password-1", Some((a, "talent")), false)
        .await;
    let t2 = ctx
        .create_user("t2@a.test", "password-2", Some((a, "talent")), false)
        .await;
    let t3 = ctx
        .create_user("t3@b.test", "password-3", Some((b, "talent")), false)
        .await;
    seed_conversation(&ctx, a, t1).await;
    let other = seed_conversation(&ctx, a, t2).await;
    seed_conversation(&ctx, b, t3).await;

    let mut tx = as_user(&ctx, a, t1).await;
    for table in [
        "conversation_sessions",
        "conversation_turns",
        "conversation_audio",
    ] {
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(n, 1, "{table} visible rows for t1");
    }
    let updated = sqlx::query("UPDATE conversation_sessions SET title = 'x' WHERE id = $1")
        .bind(other)
        .execute(&mut *tx)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(updated, 0);
    for (org, user) in [(a, t2), (b, t1)] {
        let mut sp = tx.begin().await.unwrap();
        let err = sqlx::query(
            "INSERT INTO conversation_sessions (organization_id, user_id, kind, title)
             VALUES ($1, $2, 'interview', 'x')",
        )
        .bind(org)
        .bind(user)
        .execute(&mut *sp)
        .await
        .unwrap_err();
        assert!(err.to_string().contains("row-level security"), "{err}");
        sp.rollback().await.unwrap();
    }
    tx.rollback().await.unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM conversation_turns")
        .fetch_one(&ctx.app)
        .await
        .unwrap();
    assert_eq!(n, 0);
    ctx.cleanup().await;
}

const ADMIN_READ_TABLES: [&str; 6] = [
    "pronunciation_attempts",
    "exam_sessions",
    "exam_answers",
    "placement_tests",
    "conversation_sessions",
    "conversation_turns",
];

async fn visible(tx: &mut sqlx::Transaction<'static, sqlx::Postgres>, table: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
        .fetch_one(&mut **tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn org_admin_read_policy() {
    let Some(ctx) = common::setup().await else { return };
    let a = ctx.create_org("Org A").await;
    let b = ctx.create_org("Org B").await;
    let admin_a = ctx
        .create_user("admin@a.test", "password-1", Some((a, "org_admin")), false)
        .await;
    let admin_b = ctx
        .create_user("admin@b.test", "password-1", Some((b, "org_admin")), false)
        .await;
    let disabled = ctx
        .create_user("old@a.test", "password-1", Some((a, "org_admin")), false)
        .await;
    sqlx::query("UPDATE org_memberships SET disabled_at = now() WHERE user_id = $1")
        .bind(disabled)
        .execute(&ctx.owner)
        .await
        .unwrap();
    let t1 = ctx
        .create_user("t1@a.test", "password-1", Some((a, "talent")), false)
        .await;
    let t2 = ctx
        .create_user("t2@a.test", "password-1", Some((a, "talent")), false)
        .await;
    let tb = ctx
        .create_user("t@b.test", "password-1", Some((b, "talent")), false)
        .await;
    for (org, user) in [(a, t1), (a, t2), (b, tb)] {
        seed_attempt(&ctx, org, user).await;
        seed_exam(&ctx, org, user).await;
        seed_conversation(&ctx, org, user).await;
    }

    // The admin of A reads both talents of A (results only, never audio).
    let mut tx = as_user(&ctx, a, admin_a).await;
    for table in ADMIN_READ_TABLES {
        assert_eq!(visible(&mut tx, table).await, 2, "{table} for admin A");
    }
    for table in ["pronunciation_audio", "conversation_audio"] {
        assert_eq!(visible(&mut tx, table).await, 0, "{table} for admin A");
    }
    // Read-only: updates and deletes through the admin context touch nothing.
    for sql in [
        "UPDATE pronunciation_attempts SET target_text = 'x'",
        "UPDATE exam_sessions SET title = 'x'",
        "UPDATE conversation_sessions SET title = 'x'",
        "DELETE FROM conversation_turns",
        "DELETE FROM placement_tests",
    ] {
        let n = sqlx::query(sql).execute(&mut *tx).await.unwrap().rows_affected();
        assert_eq!(n, 0, "{sql}");
    }
    tx.rollback().await.unwrap();

    // Admin of A pretending to be in B (no membership there) sees nothing of B.
    let mut tx = as_user(&ctx, b, admin_a).await;
    for table in ADMIN_READ_TABLES {
        assert_eq!(visible(&mut tx, table).await, 0, "{table} for admin A in B");
    }
    tx.rollback().await.unwrap();

    // Admin of B sees only B; a disabled admin of A sees nothing; a talent sees only itself.
    for (org, user, expected) in [(b, admin_b, 1), (a, disabled, 0), (a, t1, 1)] {
        let mut tx = as_user(&ctx, org, user).await;
        for table in ADMIN_READ_TABLES {
            assert_eq!(visible(&mut tx, table).await, expected, "{table} for {user}");
        }
        tx.rollback().await.unwrap();
    }
    ctx.cleanup().await;
}
