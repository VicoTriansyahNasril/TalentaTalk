use std::net::SocketAddr;

use anyhow::{Context, Result};
use talentatalk_api::{config::Config, openapi::ApiDoc, router, state::AppState};
use tokio::{net::TcpListener, signal};
use tracing_subscriber::{EnvFilter, fmt, prelude::*};
use utoipa::OpenApi;

#[tokio::main]
async fn main() -> Result<()> {
    // `talentatalk-api export-openapi <path>` writes the OpenAPI document and exits.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("export-openapi") {
        let path = args.get(2).context("usage: export-openapi <path>")?;
        std::fs::write(path, ApiDoc::openapi().to_pretty_json()? + "\n")?;
        return Ok(());
    }

    // `talentatalk-api gen-jwt-key` prints a fresh ES256 key pair as .env lines.
    if args.get(1).map(String::as_str) == Some("gen-jwt-key") {
        let (private, public) = talentatalk_api::auth::jwt::generate_pem_pair()?;
        let one_line = |pem: &str| pem.trim_end().replace('\n', "\\n");
        println!("JWT_PRIVATE_KEY=\"{}\"", one_line(&private));
        println!("JWT_PUBLIC_KEY=\"{}\"", one_line(&public));
        return Ok(());
    }

    let _ = dotenvy::from_filename("../../.env");
    let _ = dotenvy::dotenv();

    // `talentatalk-api create-platform-admin` bootstraps the first platform admin from
    // PLATFORM_ADMIN_NAME / PLATFORM_ADMIN_EMAIL / PLATFORM_ADMIN_PASSWORD.
    if args.get(1).map(String::as_str) == Some("create-platform-admin") {
        let var = |k: &str| std::env::var(k).with_context(|| format!("{k} is required"));
        let pool = sqlx::PgPool::connect(&var("DATABASE_URL")?).await?;
        let created = talentatalk_api::orgs::create_platform_admin(
            &pool,
            &std::env::var("PLATFORM_ADMIN_NAME").unwrap_or_else(|_| "Platform Admin".into()),
            &var("PLATFORM_ADMIN_EMAIL")?,
            &var("PLATFORM_ADMIN_PASSWORD")?,
        )
        .await?;
        println!(
            "{}",
            if created {
                "platform admin created"
            } else {
                "platform admin already exists"
            }
        );
        return Ok(());
    }
    // `talentatalk-api seed-default-placement` adds the global "Pre-test Bawaan" set when no
    // global placement set exists.
    if args.get(1).map(String::as_str) == Some("seed-default-placement") {
        let url = std::env::var("DATABASE_URL").context("DATABASE_URL is required")?;
        let pool = sqlx::PgPool::connect(&url).await?;
        let created = talentatalk_api::assessment::default_set::seed(&pool).await?;
        println!(
            "{}",
            if created.is_some() {
                "default placement set created"
            } else {
                "a global placement set already exists"
            }
        );
        return Ok(());
    }
    // `talentatalk-api create-bucket` creates the S3 bucket for recordings (idempotent).
    if args.get(1).map(String::as_str) == Some("create-bucket") {
        let config = Config::from_env()?;
        let store = talentatalk_api::storage::S3Store::new(&config.storage)?;
        let created = store.create_bucket().await?;
        println!(
            "{}",
            if created {
                "bucket ready"
            } else {
                "bucket already exists"
            }
        );
        return Ok(());
    }
    // `talentatalk-api purge-expired` runs the retention sweep once (see `retention`).
    if args.get(1).map(String::as_str) == Some("purge-expired") {
        let config = Config::from_env()?;
        let state = AppState::lazy(&config)?;
        let report = talentatalk_api::retention::purge(&state, &config.retention).await?;
        println!(
            "deleted {} finished jobs and {} recordings",
            report.jobs, report.recordings
        );
        return Ok(());
    }
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with(fmt::layer().json().flatten_event(true))
        .init();

    let config = Config::from_env()?;
    let state = AppState::lazy(&config)?;

    if config.migrate_on_start {
        run_migrations(&config, &state).await;
    }

    let runner = config
        .job_runner_enabled
        .then(|| talentatalk_api::jobs::spawn(state.clone(), config.job_concurrency));
    let sweeper = config
        .job_runner_enabled
        .then(|| talentatalk_api::retention::spawn(state.clone()));

    let listener = TcpListener::bind(config.addr).await?;
    tracing::info!(addr = %config.addr, "talentatalk-api listening");
    let app = router(state, &config).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    // Let in-flight jobs finish; whatever is still running afterwards is picked up again
    // by another runner once its lease expires.
    if let Some(sweeper) = sweeper {
        sweeper.abort();
    }
    if let Some(runner) = runner {
        runner.shutdown(std::time::Duration::from_secs(30)).await;
    }
    tracing::info!("shut down cleanly");
    Ok(())
}

/// Migrations run as the schema owner (`MIGRATION_DATABASE_URL`); the runtime role
/// cannot create tables. Failures are logged so the API still starts and reports "not ready".
async fn run_migrations(config: &Config, state: &AppState) {
    let result = match &config.migration_database_url {
        Some(url) => match sqlx::PgPool::connect(url).await {
            Ok(owner) => {
                let r = sqlx::migrate!("./migrations").run(&owner).await;
                owner.close().await;
                r
            }
            Err(err) => {
                tracing::warn!(error = %err, "cannot connect with MIGRATION_DATABASE_URL");
                return;
            }
        },
        None => sqlx::migrate!("./migrations").run(&state.db).await,
    };
    match result {
        Ok(()) => tracing::info!("database migrations applied"),
        Err(err) => tracing::warn!(error = %err, "migrations not applied"),
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut s) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! { () = ctrl_c => {}, () = terminate => {} }
}
