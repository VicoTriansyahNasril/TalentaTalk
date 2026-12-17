use std::{sync::Arc, time::Duration};

use anyhow::{Context, Result};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::sync::Notify;
use tonic::transport::{Channel, Endpoint};

use crate::{
    auth::jwt::JwtKeys,
    config::Config,
    conversation::ai::{ConversationAi, GrpcConversationAi},
    scoring::{GrpcScorer, Scorer},
    storage::ObjectStore,
};

/// Shared, cheaply clonable application state.
#[derive(Clone)]
pub struct AppState {
    /// Runtime pool (role `talentatalk_app`, subject to RLS).
    pub db: PgPool,
    pub redis: redis::Client,
    pub ai: Channel,
    /// Pronunciation scoring (gRPC to the AI service; replaced by fakes in tests).
    pub scorer: Arc<dyn Scorer>,
    /// Transcription, replies and summaries (gRPC; replaced by fakes in tests).
    pub conversation_ai: Arc<dyn ConversationAi>,
    /// Shared Redis connection for realtime events.
    pub publisher: crate::realtime::Publisher,
    /// Wakes the job runner when a job is queued (it also polls every second).
    pub jobs_wake: Arc<Notify>,
    pub jwt: Arc<JwtKeys>,
    pub config: Arc<Config>,
    /// Recordings (S3-compatible; in-memory in tests).
    pub store: Arc<dyn ObjectStore>,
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
        let scorer = Arc::new(GrpcScorer::new(ai.clone(), GrpcScorer::DEFAULT_TIMEOUT));
        let conversation_ai = Arc::new(GrpcConversationAi::new(ai.clone()));
        let store = crate::storage::from_config(&config.storage)?;
        Ok(Self {
            db,
            redis,
            ai,
            scorer,
            conversation_ai,
            publisher: crate::realtime::Publisher::default(),
            jobs_wake: Arc::new(Notify::new()),
            jwt: Arc::new(jwt),
            config: Arc::new(config.clone()),
            store,
        })
    }

    /// Same state with another scorer (tests).
    pub fn with_scorer(mut self, scorer: Arc<dyn Scorer>) -> Self {
        self.scorer = scorer;
        self
    }

    /// Same state with another object store (tests).
    pub fn with_store(mut self, store: Arc<dyn ObjectStore>) -> Self {
        self.store = store;
        self
    }

    /// Same state with another conversation AI (tests).
    pub fn with_conversation_ai(mut self, ai: Arc<dyn ConversationAi>) -> Self {
        self.conversation_ai = ai;
        self
    }
}
