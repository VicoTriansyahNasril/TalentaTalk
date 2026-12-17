//! S3-compatible store over `reqwest` with path-style addressing (`{endpoint}/{bucket}/{key}`),
//! which RustFS, MinIO and AWS S3 all accept.

use std::time::Duration;

use futures::future::BoxFuture;
use reqwest::{Method, StatusCode, Url};

use super::{
    ObjectStore, StorageConfig, StoreError,
    sigv4::{self, Credentials},
};

const TIMEOUT: Duration = Duration::from_secs(10);

pub struct S3Store {
    client: reqwest::Client,
    endpoint: Url,
    host: String,
    bucket: String,
    region: String,
    access_key: String,
    secret_key: String,
}

impl S3Store {
    pub fn new(config: &StorageConfig) -> anyhow::Result<Self> {
        let endpoint = Url::parse(config.endpoint.trim_end_matches('/'))
            .map_err(|e| anyhow::anyhow!("invalid S3_ENDPOINT: {e}"))?;
        let host = match (endpoint.host_str(), endpoint.port()) {
            (Some(h), Some(p)) => format!("{h}:{p}"),
            (Some(h), None) => h.to_owned(),
            _ => anyhow::bail!("S3_ENDPOINT needs a host"),
        };
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .connect_timeout(Duration::from_secs(3))
            .build()?;
        Ok(Self {
            client,
            endpoint,
            host,
            bucket: config.bucket.clone(),
            region: config.region.clone(),
            access_key: config.access_key.clone(),
            secret_key: config.secret_key.0.clone(),
        })
    }

    fn path(&self, key: Option<&str>) -> String {
        let base = self.endpoint.path().trim_end_matches('/');
        match key {
            Some(key) => format!("{base}/{}/{key}", self.bucket),
            None => format!("{base}/{}", self.bucket),
        }
    }

    async fn send(
        &self,
        method: Method,
        key: Option<&str>,
        body: &[u8],
        content_type: Option<&str>,
    ) -> Result<reqwest::Response, StoreError> {
        let path = self.path(key);
        let amz_date = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
        let payload_sha256 = sigv4::sha256_hex(body);
        let auth = sigv4::authorization(
            &sigv4::Request {
                method: method.as_str(),
                path: &path,
                host: &self.host,
                amz_date: &amz_date,
                payload_sha256: &payload_sha256,
            },
            &Credentials {
                access_key: &self.access_key,
                secret_key: &self.secret_key,
                region: &self.region,
            },
        );
        let mut url = self.endpoint.clone();
        url.set_path(&sigv4::uri_encode_path(&path));
        let mut req = self
            .client
            .request(method, url)
            .header("x-amz-date", amz_date)
            .header("x-amz-content-sha256", payload_sha256)
            .header("authorization", auth)
            .body(body.to_vec());
        if let Some(ct) = content_type {
            req = req.header("content-type", ct);
        }
        req.send()
            .await
            .map_err(|e| StoreError::Unavailable(format!("request failed: {e}")))
    }

    /// Creates the bucket unless it already exists; returns whether it was created.
    pub async fn create_bucket(&self) -> Result<bool, StoreError> {
        if self.check().await.is_ok() {
            return Ok(false);
        }
        let res = self.send(Method::PUT, None, b"", None).await?;
        match res.status() {
            s if s.is_success() => Ok(true),
            StatusCode::CONFLICT => Ok(false),
            s => Err(unexpected(s, res).await),
        }
    }
}

async fn unexpected(status: StatusCode, res: reqwest::Response) -> StoreError {
    let body = res.text().await.unwrap_or_default();
    let code = body
        .split("<Code>")
        .nth(1)
        .and_then(|s| s.split("</Code>").next())
        .unwrap_or("");
    StoreError::Unavailable(format!("unexpected status {status} {code}"))
}

impl ObjectStore for S3Store {
    fn put<'a>(
        &'a self,
        key: &'a str,
        data: &'a [u8],
        content_type: &'a str,
    ) -> BoxFuture<'a, Result<(), StoreError>> {
        Box::pin(async move {
            let res = self
                .send(Method::PUT, Some(key), data, Some(content_type))
                .await?;
            if res.status().is_success() {
                Ok(())
            } else {
                Err(unexpected(res.status(), res).await)
            }
        })
    }

    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<Vec<u8>>, StoreError>> {
        Box::pin(async move {
            let res = self.send(Method::GET, Some(key), b"", None).await?;
            match res.status() {
                s if s.is_success() => res
                    .bytes()
                    .await
                    .map(|b| Some(b.to_vec()))
                    .map_err(|e| StoreError::Unavailable(format!("read failed: {e}"))),
                StatusCode::NOT_FOUND => Ok(None),
                s => Err(unexpected(s, res).await),
            }
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), StoreError>> {
        Box::pin(async move {
            let res = self.send(Method::DELETE, Some(key), b"", None).await?;
            match res.status() {
                s if s.is_success() => Ok(()),
                StatusCode::NOT_FOUND => Ok(()),
                s => Err(unexpected(s, res).await),
            }
        })
    }

    fn check(&self) -> BoxFuture<'_, Result<(), StoreError>> {
        Box::pin(async move {
            let res = self.send(Method::HEAD, None, b"", None).await?;
            if res.status().is_success() {
                Ok(())
            } else {
                Err(StoreError::Unavailable(format!("bucket check: {}", res.status())))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_style_paths_and_host() {
        let store = S3Store::new(&StorageConfig {
            endpoint: "http://localhost:9200/".into(),
            ..StorageConfig::default()
        })
        .unwrap();
        assert_eq!(store.host, "localhost:9200");
        assert_eq!(store.path(None), "/talentatalk-audio");
        assert_eq!(store.path(Some("audio/x.wav")), "/talentatalk-audio/audio/x.wav");
        let https = S3Store::new(&StorageConfig {
            endpoint: "https://s3.example.test".into(),
            ..StorageConfig::default()
        })
        .unwrap();
        assert_eq!(https.host, "s3.example.test");
        assert!(
            S3Store::new(&StorageConfig {
                endpoint: "not a url".into(),
                ..StorageConfig::default()
            })
            .is_err()
        );
    }
}
