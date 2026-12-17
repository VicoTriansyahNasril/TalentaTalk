//! Opaque refresh tokens: random 256-bit values, stored only as SHA-256, rotated on every
//! use. Presenting a token that was already rotated or revoked revokes its whole family.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Duration, Utc};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub const REFRESH_TTL_DAYS: i64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Client {
    Mobile,
    Web,
}

impl Client {
    pub fn as_str(self) -> &'static str {
        match self {
            Client::Mobile => "mobile",
            Client::Web => "web",
        }
    }

    fn parse(s: &str) -> Self {
        if s == "web" { Client::Web } else { Client::Mobile }
    }
}

pub fn generate() -> String {
    let bytes: [u8; 32] = rand::random();
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

#[derive(Debug, sqlx::FromRow)]
pub struct StoredToken {
    pub id: Uuid,
    pub user_id: Uuid,
    pub family_id: Uuid,
    pub organization_id: Option<Uuid>,
    pub client: String,
    pub expires_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub replaced_by: Option<Uuid>,
}

impl StoredToken {
    pub fn client(&self) -> Client {
        Client::parse(&self.client)
    }

    /// Already rotated or revoked: presenting it again means it leaked.
    pub fn is_spent(&self) -> bool {
        self.revoked_at.is_some() || self.replaced_by.is_some()
    }
}

/// Inserts a new token; returns `(row id, plaintext token)`.
pub async fn issue(
    conn: &mut PgConnection,
    user_id: Uuid,
    family_id: Uuid,
    organization_id: Option<Uuid>,
    client: Client,
) -> Result<(Uuid, String), sqlx::Error> {
    let token = generate();
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO refresh_tokens (id, user_id, token_hash, family_id, organization_id, client, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(user_id)
    .bind(hash(&token))
    .bind(family_id)
    .bind(organization_id)
    .bind(client.as_str())
    .bind(Utc::now() + Duration::days(REFRESH_TTL_DAYS))
    .execute(conn)
    .await?;
    Ok((id, token))
}

pub async fn find_for_update(
    conn: &mut PgConnection,
    token: &str,
) -> Result<Option<StoredToken>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, user_id, family_id, organization_id, client, expires_at, revoked_at, replaced_by
         FROM refresh_tokens WHERE token_hash = $1 FOR UPDATE",
    )
    .bind(hash(token))
    .fetch_optional(conn)
    .await
}

pub async fn mark_rotated(conn: &mut PgConnection, id: Uuid, replaced_by: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE refresh_tokens SET revoked_at = now(), replaced_by = $2 WHERE id = $1")
        .bind(id)
        .bind(replaced_by)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn revoke_family(conn: &mut PgConnection, family_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE refresh_tokens SET revoked_at = now() WHERE family_id = $1 AND revoked_at IS NULL")
        .bind(family_id)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn revoke_user(
    pool: &PgPool,
    user_id: Uuid,
    organization_id: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = now()
         WHERE user_id = $1 AND revoked_at IS NULL
           AND ($2::uuid IS NULL OR organization_id = $2)",
    )
    .bind(user_id)
    .bind(organization_id)
    .execute(pool)
    .await?;
    Ok(())
}
