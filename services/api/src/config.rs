use std::{env, net::SocketAddr};

use anyhow::{Context, Result, bail};

use crate::storage::{Secret, StorageConfig, StorageProvider};

/// Runtime configuration, read from environment variables (see `.env.example`).
/// `Debug` redacts passwords in URLs and every key/token.
#[derive(Clone)]
pub struct Config {
    pub addr: SocketAddr,
    /// Runtime connection as the restricted role `talentatalk_app` (subject to RLS).
    pub database_url: String,
    /// Owner connection used only to run migrations. Falls back to `database_url`.
    pub migration_database_url: Option<String>,
    pub redis_url: String,
    pub ai_grpc_url: String,
    pub cors_origins: Vec<String>,
    pub migrate_on_start: bool,
    /// ES256 private key (PKCS#8 PEM). Literal `\n` sequences are accepted.
    pub jwt_private_key_pem: String,
    /// ES256 public key (SPKI PEM).
    pub jwt_public_key_pem: String,
    /// Adds `Secure` to the web refresh cookie. Browsers accept Secure cookies on
    /// http://localhost, so this stays true in development too.
    pub cookie_secure: bool,
    /// Take the client IP from the first `X-Forwarded-For` entry (behind a trusted proxy).
    pub trust_proxy: bool,
    /// Prefix for Redis keys (rate limits, caches); lets environments share one Redis.
    pub redis_namespace: String,
    /// Run the scoring job runner in this process (`JOB_RUNNER_ENABLED`, default true).
    pub job_runner_enabled: bool,
    /// Jobs processed concurrently by the runner (`JOB_CONCURRENCY`, default 4).
    pub job_concurrency: usize,
    /// Where recordings are stored (`STORAGE_PROVIDER`, `S3_*`).
    pub storage: StorageConfig,
    /// How long finished jobs and recordings are kept.
    pub retention: RetentionConfig,
    /// Enables `GET /metrics` for scrapers presenting this bearer token (`METRICS_TOKEN`).
    pub metrics_token: Option<Secret>,
}

/// Retention windows in days (`JOB_RETENTION_DAYS`, `FAILED_JOB_RETENTION_DAYS`,
/// `AUDIO_RETENTION_DAYS`; `AUDIO_RETENTION_DAYS=0` keeps recordings forever).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionConfig {
    pub job_days: u32,
    pub failed_job_days: u32,
    pub audio_days: u32,
}

impl Default for RetentionConfig {
    fn default() -> Self {
        Self {
            job_days: 7,
            failed_job_days: 30,
            audio_days: 90,
        }
    }
}

impl Config {
    pub fn from_env() -> Result<Self> {
        Ok(Self {
            addr: var_or("API_ADDR", "0.0.0.0:8200")
                .parse()
                .context("API_ADDR must be host:port")?,
            database_url: env::var("DATABASE_URL").context("DATABASE_URL is required")?,
            migration_database_url: env::var("MIGRATION_DATABASE_URL").ok().filter(|s| !s.is_empty()),
            redis_url: var_or("REDIS_URL", "redis://localhost:56380"),
            ai_grpc_url: var_or("AI_GRPC_URL", "http://localhost:50051"),
            cors_origins: var_or("CORS_ORIGINS", "http://localhost:5174")
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect(),
            migrate_on_start: var_or("MIGRATE_ON_START", "true") == "true",
            jwt_private_key_pem: pem_var("JWT_PRIVATE_KEY")?,
            jwt_public_key_pem: pem_var("JWT_PUBLIC_KEY")?,
            cookie_secure: var_or("COOKIE_SECURE", "true") == "true",
            trust_proxy: var_or("TRUST_PROXY", "false") == "true",
            redis_namespace: var_or("REDIS_NAMESPACE", "tt"),
            job_runner_enabled: var_or("JOB_RUNNER_ENABLED", "true") == "true",
            job_concurrency: var_or("JOB_CONCURRENCY", "4")
                .parse()
                .context("JOB_CONCURRENCY must be a number")?,
            storage: storage_from_env()?,
            retention: RetentionConfig {
                job_days: days_var("JOB_RETENTION_DAYS", 7)?,
                failed_job_days: days_var("FAILED_JOB_RETENTION_DAYS", 30)?,
                audio_days: days_var("AUDIO_RETENTION_DAYS", 90)?,
            },
            metrics_token: env::var("METRICS_TOKEN")
                .ok()
                .filter(|t| !t.trim().is_empty())
                .map(Secret),
        })
    }
}

fn var_or(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_owned())
}

fn pem_var(key: &str) -> Result<String> {
    let raw = env::var(key).with_context(|| format!("{key} is required (run `just gen-jwt-key`)"))?;
    Ok(raw.replace("\\n", "\n"))
}

fn storage_from_env() -> Result<StorageConfig> {
    let defaults = StorageConfig::default();
    let provider = match var_or("STORAGE_PROVIDER", "s3").as_str() {
        "s3" => StorageProvider::S3,
        "memory" => StorageProvider::Memory,
        other => bail!("STORAGE_PROVIDER must be s3 or memory, got {other}"),
    };
    Ok(StorageConfig {
        provider,
        endpoint: var_or("S3_ENDPOINT", &defaults.endpoint),
        region: var_or("S3_REGION", &defaults.region),
        bucket: var_or("S3_BUCKET", &defaults.bucket),
        access_key: var_or("S3_ACCESS_KEY", ""),
        secret_key: Secret(var_or("S3_SECRET_KEY", "")),
    })
}

fn days_var(key: &str, default: u32) -> Result<u32> {
    match env::var(key) {
        Ok(v) if !v.trim().is_empty() => v
            .trim()
            .parse()
            .with_context(|| format!("{key} must be a number of days")),
        _ => Ok(default),
    }
}

/// `scheme://user:***@host/...` — hides the password part of a connection URL.
fn redact_url(url: &str) -> String {
    match (url.find("://"), url.rfind('@')) {
        (Some(scheme), Some(at)) if at > scheme + 3 => {
            let userinfo = &url[scheme + 3..at];
            let user = userinfo.split(':').next().unwrap_or("");
            format!("{}{user}:***{}", &url[..scheme + 3], &url[at..])
        }
        _ => url.to_owned(),
    }
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("addr", &self.addr)
            .field("database_url", &redact_url(&self.database_url))
            .field(
                "migration_database_url",
                &self.migration_database_url.as_deref().map(redact_url),
            )
            .field("redis_url", &redact_url(&self.redis_url))
            .field("ai_grpc_url", &self.ai_grpc_url)
            .field("cors_origins", &self.cors_origins)
            .field("migrate_on_start", &self.migrate_on_start)
            .field("jwt_private_key_pem", &"***")
            .field("jwt_public_key_pem", &"(public key)")
            .field("cookie_secure", &self.cookie_secure)
            .field("trust_proxy", &self.trust_proxy)
            .field("redis_namespace", &self.redis_namespace)
            .field("job_runner_enabled", &self.job_runner_enabled)
            .field("job_concurrency", &self.job_concurrency)
            .field("storage", &self.storage)
            .field("retention", &self.retention)
            .field("metrics_token", &self.metrics_token)
            .finish()
    }
}
