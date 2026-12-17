use std::{sync::Arc, time::Duration};

use anyhow::{Context, Result};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tonic::transport::{Channel, Endpoint};

use crate::{auth::jwt::JwtKeys, config::Config};

/// Shared, cheaply clonable application state.
#[derive(Clone)]
pub struct AppState {
    /// Runtime pool (role `talentatalk_app`, subject to RLS).
    pub db: PgPool,
    pub redis: redis::Client,
    pub ai: Channel,
    pub jwt: Arc<JwtKeys>,
    pub config: Arc<Config>,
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
        Self::with_pool(config, db)
    }

    /// State over an existing pool (used by integration tests).
    pub fn with_pool(config: &Config, db: PgPool) -> Result<Self> {
        let redis = redis::Client::open(config.redis_url.as_str()).context("invalid REDIS_URL")?;
        let ai = Endpoint::from_shared(config.ai_grpc_url.clone())
            .context("invalid AI_GRPC_URL")?
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(30))
            .connect_lazy();
        let jwt = JwtKeys::from_pem(&config.jwt_private_key_pem, &config.jwt_public_key_pem)?;
        Ok(Self {
            db,
            redis,
            ai,
            jwt: Arc::new(jwt),
            config: Arc::new(config.clone()),
        })
    }
}
