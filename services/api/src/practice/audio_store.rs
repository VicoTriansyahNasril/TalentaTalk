//! Storage for practice and exam recordings. The clip goes to object storage
//! (`storage::ObjectStore`); `pronunciation_audio` keeps the key, owner and RLS. Rows from
//! before M7 carry the bytes in `data` and are still served.

use uuid::Uuid;

use crate::{
    db::Tx,
    storage::{self, ObjectStore, StoreError, Upload},
};

pub struct StoredAudio {
    pub mime_type: String,
    pub data: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<AudioError> for crate::error::ApiError {
    fn from(err: AudioError) -> Self {
        match err {
            AudioError::Db(e) => e.into(),
            AudioError::Store(e) => e.into(),
        }
    }
}

/// Uploads the clip and records it. The returned guard deletes the object again unless the
/// caller calls `keep()` after its transaction committed.
pub async fn put(
    tx: &mut Tx,
    store: &std::sync::Arc<dyn ObjectStore>,
    attempt_id: Uuid,
    org: Uuid,
    user: Uuid,
    mime_type: &str,
    data: &[u8],
) -> Result<Upload, AudioError> {
    let key = storage::pronunciation_key(org, user, attempt_id);
    let upload = Upload::put(store, key, data, mime_type).await?;
    sqlx::query(
        "INSERT INTO pronunciation_audio (attempt_id, organization_id, user_id, mime_type, object_key)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(attempt_id)
    .bind(org)
    .bind(user)
    .bind(mime_type)
    .bind(upload.key())
    .execute(&mut **tx)
    .await?;
    Ok(upload)
}

/// The caller's own recording (RLS and the explicit `user_id` filter both apply). A row whose
/// object is gone counts as missing.
pub async fn get(
    tx: &mut Tx,
    store: &dyn ObjectStore,
    attempt_id: Uuid,
    user: Uuid,
) -> Result<Option<StoredAudio>, AudioError> {
    let row: Option<(String, Option<Vec<u8>>, Option<String>)> = sqlx::query_as(
        "SELECT mime_type, data, object_key FROM pronunciation_audio WHERE attempt_id = $1 AND user_id = $2",
    )
    .bind(attempt_id)
    .bind(user)
    .fetch_optional(&mut **tx)
    .await?;
    load(store, row).await
}

/// Resolves an audio row (`mime_type`, inline `data`, `object_key`) to its bytes.
pub(crate) async fn load(
    store: &dyn ObjectStore,
    row: Option<(String, Option<Vec<u8>>, Option<String>)>,
) -> Result<Option<StoredAudio>, AudioError> {
    let Some((mime_type, data, key)) = row else {
        return Ok(None);
    };
    let data = match (data, key) {
        (Some(data), _) => Some(data),
        (None, Some(key)) => store.get(&key).await?,
        (None, None) => None,
    };
    Ok(data.map(|data| StoredAudio { mime_type, data }))
}
