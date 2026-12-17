//! Storage for practice recordings. M3 keeps clips in Postgres (`pronunciation_audio`), in the
//! same transaction as the attempt and its job; moving them to object storage only changes
//! this module.

use uuid::Uuid;

use crate::db::Tx;

pub struct StoredAudio {
    pub mime_type: String,
    pub data: Vec<u8>,
}

pub async fn put(
    tx: &mut Tx,
    attempt_id: Uuid,
    org: Uuid,
    user: Uuid,
    mime_type: &str,
    data: &[u8],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO pronunciation_audio (attempt_id, organization_id, user_id, mime_type, data)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(attempt_id)
    .bind(org)
    .bind(user)
    .bind(mime_type)
    .bind(data)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// The caller's own recording (RLS and the explicit `user_id` filter both apply).
pub async fn get(tx: &mut Tx, attempt_id: Uuid, user: Uuid) -> Result<Option<StoredAudio>, sqlx::Error> {
    let row: Option<(String, Vec<u8>)> = sqlx::query_as(
        "SELECT mime_type, data FROM pronunciation_audio WHERE attempt_id = $1 AND user_id = $2",
    )
    .bind(attempt_id)
    .bind(user)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(|(mime_type, data)| StoredAudio { mime_type, data }))
}
