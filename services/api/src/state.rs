use std::time::Duration;

use anyhow::{Context, Result};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tonic::transport::{Channel, Endpoint};

use crate::config::Config;

/// Shared, cheaply clonable application state.
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub redis: redis::Client,
    pub ai: Channel,
}

impl AppState {
    /// Builds state without opening connections, so the API can start (and report
    /// "not ready") while a dependency is still down.
    pub fn lazy(config: &Config) -> Result<Self> {
        let db = PgPoolOptions::new()
            .max_connections(20)
            .acquire_timeout(Duration::from_secs(3))
            .connect_lazy(&config.database_url)
            .context("invalid DATABASE_URL")?;
        let redis = redis::Client::open(config.redis_url.as_str()).context("invalid REDIS_URL")?;
        let ai = Endpoint::from_shared(config.ai_grpc_url.clone())
            .context("invalid AI_GRPC_URL")?
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(30))
            .connect_lazy();
        Ok(Self { db, redis, ai })
    }
}
