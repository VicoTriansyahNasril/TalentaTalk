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

    let _ = dotenvy::from_filename("../../.env");
    let _ = dotenvy::dotenv();
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with(fmt::layer().json().flatten_event(true))
        .init();

    let config = Config::from_env()?;
    let state = AppState::lazy(&config)?;

    if config.migrate_on_start {
        match sqlx::migrate!("./migrations").run(&state.db).await {
            Ok(()) => tracing::info!("database migrations applied"),
            Err(err) => tracing::warn!(error = %err, "migrations not applied (database unreachable?)"),
        }
    }

    let listener = TcpListener::bind(config.addr).await?;
    tracing::info!(addr = %config.addr, "talentatalk-api listening");
    axum::serve(listener, router(state, &config))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    tracing::info!("shut down cleanly");
    Ok(())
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
