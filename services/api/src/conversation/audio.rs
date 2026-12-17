//! Storage for spoken conversation turns (Postgres for now, like practice recordings).

use uuid::Uuid;

use crate::{db::Tx, practice::audio_store::StoredAudio};

pub async fn put(
    tx: &mut Tx,
    turn_id: Uuid,
    org: Uuid,
    user: Uuid,
    mime_type: &str,
    data: &[u8],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO conversation_audio (turn_id, organization_id, user_id, mime_type, data)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(turn_id)
    .bind(org)
    .bind(user)
    .bind(mime_type)
    .bind(data)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn get(tx: &mut Tx, turn_id: Uuid, user: Uuid) -> Result<Option<StoredAudio>, sqlx::Error> {
    let row: Option<(String, Vec<u8>)> =
        sqlx::query_as("SELECT mime_type, data FROM conversation_audio WHERE turn_id = $1 AND user_id = $2")
            .bind(turn_id)
            .bind(user)
            .fetch_optional(&mut **tx)
            .await?;
    Ok(row.map(|(mime_type, data)| StoredAudio { mime_type, data }))
}
