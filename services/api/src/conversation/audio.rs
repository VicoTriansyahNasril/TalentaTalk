//! Storage for spoken conversation turns: object storage plus the `conversation_audio` index
//! row, exactly like practice recordings (`practice::audio_store`).

use uuid::Uuid;

use crate::{
    db::Tx,
    practice::audio_store::{AudioError, StoredAudio, load},
    storage::{self, ObjectStore, Upload},
};

pub async fn put(
    tx: &mut Tx,
    store: &std::sync::Arc<dyn ObjectStore>,
    turn_id: Uuid,
    org: Uuid,
    user: Uuid,
    mime_type: &str,
    data: &[u8],
) -> Result<Upload, AudioError> {
    let key = storage::conversation_key(org, user, turn_id);
    let upload = Upload::put(store, key, data, mime_type).await?;
    sqlx::query(
        "INSERT INTO conversation_audio (turn_id, organization_id, user_id, mime_type, object_key)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(turn_id)
    .bind(org)
    .bind(user)
    .bind(mime_type)
    .bind(upload.key())
    .execute(&mut **tx)
    .await?;
    Ok(upload)
}

pub async fn get(
    tx: &mut Tx,
    store: &dyn ObjectStore,
    turn_id: Uuid,
    user: Uuid,
) -> Result<Option<StoredAudio>, AudioError> {
    let row: Option<(String, Option<Vec<u8>>, Option<String>)> = sqlx::query_as(
        "SELECT mime_type, data, object_key FROM conversation_audio WHERE turn_id = $1 AND user_id = $2",
    )
    .bind(turn_id)
    .bind(user)
    .fetch_optional(&mut **tx)
    .await?;
    load(store, row).await
}
