//! In-memory object store for tests (and `STORAGE_PROVIDER=memory` experiments).

use std::{
    collections::BTreeMap,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use futures::future::BoxFuture;

use super::{ObjectStore, StoreError};

#[derive(Default)]
pub struct MemoryStore {
    objects: Mutex<BTreeMap<String, (Vec<u8>, String)>>,
    failing: AtomicBool,
}

impl MemoryStore {
    /// Makes every call fail as if the store were down (tests).
    pub fn set_failing(&self, failing: bool) {
        self.failing.store(failing, Ordering::SeqCst);
    }

    pub fn keys(&self) -> Vec<String> {
        self.objects.lock().unwrap().keys().cloned().collect()
    }

    pub fn content_type(&self, key: &str) -> Option<String> {
        self.objects.lock().unwrap().get(key).map(|(_, ct)| ct.clone())
    }

    fn guard(&self) -> Result<(), StoreError> {
        if self.failing.load(Ordering::SeqCst) {
            Err(StoreError::Unavailable("memory store set to fail".into()))
        } else {
            Ok(())
        }
    }
}

impl ObjectStore for MemoryStore {
    fn put<'a>(
        &'a self,
        key: &'a str,
        data: &'a [u8],
        content_type: &'a str,
    ) -> BoxFuture<'a, Result<(), StoreError>> {
        Box::pin(async move {
            self.guard()?;
            self.objects
                .lock()
                .unwrap()
                .insert(key.to_owned(), (data.to_vec(), content_type.to_owned()));
            Ok(())
        })
    }

    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<Vec<u8>>, StoreError>> {
        Box::pin(async move {
            self.guard()?;
            Ok(self.objects.lock().unwrap().get(key).map(|(d, _)| d.clone()))
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), StoreError>> {
        Box::pin(async move {
            self.guard()?;
            self.objects.lock().unwrap().remove(key);
            Ok(())
        })
    }

    fn check(&self) -> BoxFuture<'_, Result<(), StoreError>> {
        Box::pin(async move { self.guard() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn put_get_delete() {
        let store = MemoryStore::default();
        assert_eq!(store.get("a/b.wav").await.unwrap(), None);
        store.put("a/b.wav", b"RIFF", "audio/wav").await.unwrap();
        assert_eq!(store.get("a/b.wav").await.unwrap().as_deref(), Some(&b"RIFF"[..]));
        assert_eq!(store.content_type("a/b.wav").as_deref(), Some("audio/wav"));
        store.delete("a/b.wav").await.unwrap();
        store.delete("a/b.wav").await.unwrap();
        assert!(store.keys().is_empty());
        store.set_failing(true);
        assert!(store.check().await.is_err());
        assert!(store.put("x", b"", "audio/wav").await.is_err());
    }
}
