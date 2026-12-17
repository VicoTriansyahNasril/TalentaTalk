use std::{env, net::SocketAddr};

use anyhow::{Context, Result};

/// Runtime configuration, read from environment variables (see `.env.example`).
#[derive(Debug, Clone)]
pub struct Config {
    pub addr: SocketAddr,
    pub database_url: String,
    pub redis_url: String,
    pub ai_grpc_url: String,
    pub cors_origins: Vec<String>,
    pub migrate_on_start: bool,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        Ok(Self {
            addr: var_or("API_ADDR", "0.0.0.0:8200")
                .parse()
                .context("API_ADDR must be host:port")?,
            database_url: env::var("DATABASE_URL").context("DATABASE_URL is required")?,
            redis_url: var_or("REDIS_URL", "redis://localhost:56380"),
            ai_grpc_url: var_or("AI_GRPC_URL", "http://localhost:50051"),
            cors_origins: var_or("CORS_ORIGINS", "http://localhost:5174")
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect(),
            migrate_on_start: var_or("MIGRATE_ON_START", "true") == "true",
        })
    }
}

fn var_or(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_owned())
}
