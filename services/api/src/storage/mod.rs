//! Object storage for recordings (design §5: S3-compatible). `ObjectStore` is the seam:
//! `S3Store` talks to any S3-compatible service (RustFS locally) with SigV4-signed path-style
//! requests; `MemoryStore` keeps objects in memory for tests and local experiments.

pub mod memory;
pub mod s3;
pub mod sigv4;

use std::{fmt, sync::Arc};

use futures::future::BoxFuture;

pub use memory::MemoryStore;
pub use s3::S3Store;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The store could not be reached or answered with an unexpected status.
    #[error("object store unavailable: {0}")]
    Unavailable(String),
}

pub trait ObjectStore: Send + Sync {
    fn put<'a>(
        &'a self,
        key: &'a str,
        data: &'a [u8],
        content_type: &'a str,
    ) -> BoxFuture<'a, Result<(), StoreError>>;
    /// `None` when the object does not exist.
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<Vec<u8>>, StoreError>>;
    /// Deleting a missing object is not an error.
    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), StoreError>>;
    /// The bucket is reachable (readiness).
    fn check(&self) -> BoxFuture<'_, Result<(), StoreError>>;
}

/// A value that must never show up in logs or `Debug` output.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_empty() { "\"\"" } else { "\"***\"" })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageProvider {
    S3,
    Memory,
}

#[derive(Debug, Clone)]
pub struct StorageConfig {
    /// `STORAGE_PROVIDER`: `s3` (default) or `memory`.
    pub provider: StorageProvider,
    /// `S3_ENDPOINT`, e.g. `http://localhost:9200` (RustFS from `infra/docker-compose.yml`).
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: Secret,
}

impl StorageConfig {
    /// In-memory store (tests).
    pub fn memory() -> Self {
        Self {
            provider: StorageProvider::Memory,
            ..Self::default()
        }
    }
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            provider: StorageProvider::S3,
            endpoint: "http://localhost:9200".into(),
            region: "us-east-1".into(),
            bucket: "talentatalk-audio".into(),
            access_key: String::new(),
            secret_key: Secret::default(),
        }
    }
}

/// Builds the configured store (no network I/O).
pub fn from_config(config: &StorageConfig) -> anyhow::Result<Arc<dyn ObjectStore>> {
    Ok(match config.provider {
        StorageProvider::Memory => Arc::new(MemoryStore::default()),
        StorageProvider::S3 => Arc::new(S3Store::new(config)?),
    })
}

/// Object key of a practice/exam recording.
pub fn pronunciation_key(org: uuid::Uuid, user: uuid::Uuid, attempt: uuid::Uuid) -> String {
    format!("audio/pronunciation/{org}/{user}/{attempt}.wav")
}

/// Object key of a spoken conversation turn.
pub fn conversation_key(org: uuid::Uuid, user: uuid::Uuid, turn: uuid::Uuid) -> String {
    format!("audio/conversation/{org}/{user}/{turn}.wav")
}

/// An object written as part of a request. Dropping it without `keep()` (the transaction that
/// references it failed or was never committed) deletes the object in the background.
pub struct Upload {
    store: Arc<dyn ObjectStore>,
    key: String,
    keep: bool,
}

impl Upload {
    pub async fn put(
        store: &Arc<dyn ObjectStore>,
        key: String,
        data: &[u8],
        content_type: &str,
    ) -> Result<Self, StoreError> {
        store.put(&key, data, content_type).await?;
        Ok(Self {
            store: store.clone(),
            key,
            keep: false,
        })
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    /// Call after the referencing transaction committed.
    pub fn keep(mut self) {
        self.keep = true;
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        if self.keep {
            return;
        }
        let (store, key) = (self.store.clone(), std::mem::take(&mut self.key));
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn(async move {
                if let Err(err) = store.delete(&key).await {
                    tracing::warn!(error = %err, key, "could not delete uncommitted object");
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn upload_is_deleted_unless_kept() {
        let memory = Arc::new(MemoryStore::default());
        let store: Arc<dyn ObjectStore> = memory.clone();
        Upload::put(&store, "a.wav".into(), b"1", "audio/wav")
            .await
            .unwrap()
            .keep();
        drop(
            Upload::put(&store, "b.wav".into(), b"2", "audio/wav")
                .await
                .unwrap(),
        );
        for _ in 0..100 {
            if memory.keys() == ["a.wav"] {
                return;
            }
            tokio::task::yield_now().await;
        }
        panic!("left: {:?}", memory.keys());
    }
}
