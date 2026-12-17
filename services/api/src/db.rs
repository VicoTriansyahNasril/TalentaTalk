//! Transaction helpers that carry the request's tenant context into Postgres RLS.
//!
//! * [`scoped`]  — normal requests: sets `app.org_id` / `app.user_id` for this transaction.
//! * [`platform`] — the single cross-organization path: `SET LOCAL ROLE app_platform`.
//!   Every caller must also write an audit row with [`audit`] in the same transaction.

use serde_json::Value;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::auth::extract::AuthUser;

pub type Tx = Transaction<'static, Postgres>;

pub async fn scoped(pool: &PgPool, user: &AuthUser) -> Result<Tx, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT set_config('app.org_id', $1, true), set_config('app.user_id', $2, true)")
        .bind(user.org_id.map(|o| o.to_string()).unwrap_or_default())
        .bind(user.user_id.to_string())
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// Context for a known user without an organization (e.g. own profile, platform admin).
pub async fn as_user(pool: &PgPool, user_id: Uuid, org_id: Option<Uuid>) -> Result<Tx, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT set_config('app.org_id', $1, true), set_config('app.user_id', $2, true)")
        .bind(org_id.map(|o| o.to_string()).unwrap_or_default())
        .bind(user_id.to_string())
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

pub async fn platform(pool: &PgPool, actor: Option<Uuid>) -> Result<Tx, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL ROLE app_platform")
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT set_config('app.user_id', $1, true)")
        .bind(actor.map(|a| a.to_string()).unwrap_or_default())
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

pub struct AuditEntry<'a> {
    pub org: Option<Uuid>,
    pub actor: Option<Uuid>,
    pub action: &'a str,
    pub target_type: &'a str,
    pub target_id: Option<Uuid>,
    pub metadata: Value,
}

pub async fn audit(tx: &mut Tx, entry: AuditEntry<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO audit_logs (organization_id, actor_user_id, action, target_type, target_id, metadata)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(entry.org)
    .bind(entry.actor)
    .bind(entry.action)
    .bind(entry.target_type)
    .bind(entry.target_id)
    .bind(entry.metadata)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
