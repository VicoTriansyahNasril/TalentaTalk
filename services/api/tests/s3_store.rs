//! Round trip against a real S3-compatible server (RustFS/MinIO). Ignored by default; run with
//! `TEST_S3_ENDPOINT`, `TEST_S3_ACCESS_KEY`, `TEST_S3_SECRET_KEY` set and `-- --ignored`.

use talentatalk_api::storage::{ObjectStore, S3Store, Secret, StorageConfig};

#[tokio::test]
#[ignore = "needs a running S3-compatible server (TEST_S3_* variables)"]
async fn s3_round_trip() {
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} is required"));
    let config = StorageConfig {
        endpoint: var("TEST_S3_ENDPOINT"),
        access_key: var("TEST_S3_ACCESS_KEY"),
        secret_key: Secret(var("TEST_S3_SECRET_KEY")),
        bucket: format!("tt-test-{}", uuid::Uuid::now_v7().simple()),
        ..StorageConfig::default()
    };
    let store = S3Store::new(&config).unwrap();
    assert!(store.check().await.is_err(), "bucket does not exist yet");
    assert!(store.create_bucket().await.unwrap());
    assert!(!store.create_bucket().await.unwrap(), "second create is a no-op");
    store.check().await.unwrap();

    let key = "audio/pronunciation/a/b/c d.wav";
    assert_eq!(store.get(key).await.unwrap(), None);
    store.put(key, b"RIFF-test-bytes", "audio/wav").await.unwrap();
    assert_eq!(
        store.get(key).await.unwrap().as_deref(),
        Some(&b"RIFF-test-bytes"[..])
    );
    store.delete(key).await.unwrap();
    store.delete(key).await.unwrap();
    assert_eq!(store.get(key).await.unwrap(), None);

    let wrong = S3Store::new(&StorageConfig {
        secret_key: Secret("change-me".into()),
        ..config
    })
    .unwrap();
    assert!(
        wrong.put(key, b"x", "audio/wav").await.is_err(),
        "bad signature is rejected"
    );
}
