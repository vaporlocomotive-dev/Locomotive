mod auth;
mod config;
mod db;
mod error;
mod metacritic;
mod models;
mod routes;
mod steam;

use std::net::SocketAddr;
use std::sync::Arc;

use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use crate::config::AppConfig;
use crate::db::{now_unix_secs, Db};
use crate::metacritic::MetacriticJobManager;
use crate::routes::{build_app, AppState};
use crate::steam::SteamClient;

#[tokio::main]
async fn main() {
    let (config, startup_warnings) = match AppConfig::from_env() {
        Ok(loaded) => loaded,
        Err(err) => {
            eprintln!("Configuration error: {err}");
            std::process::exit(1);
        }
    };
    let config = Arc::new(config);

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,steam_metacritic_backend=debug")),
        )
        .init();

    for warning in startup_warnings {
        warn!("{warning}");
    }

    let db = Db::connect(&config.database_path)
        .await
        .expect("Failed to connect SQLite database");
    match db.purge_expired(now_unix_secs()).await {
        Ok(purged) => {
            if purged.deleted_metacritic > 0 || purged.deleted_players > 0 {
                info!(
                    deleted_metacritic = purged.deleted_metacritic,
                    deleted_players = purged.deleted_players,
                    "Purged expired cache entries on startup"
                );
            }
        }
        Err(err) => warn!(error = ?err, "Failed to purge expired cache on startup"),
    }
    let steam = SteamClient::new(config.steam_api_key.clone());
    let jobs = MetacriticJobManager::new();

    let state = AppState {
        config: Arc::clone(&config),
        db,
        steam,
        jobs,
    };

    let app = build_app(state);

    let addr = SocketAddr::new(config.bind_addr, config.port);
    info!(
        "Steam Backlog x Metacritic backend listening on http://{} (public_url={}, steam_api_configured={})",
        addr,
        config.public_url,
        config.steam_api_key.is_some()
    );

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Failed to bind TCP listener");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("Server error");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        } else {
            std::future::pending::<()>().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
    info!("Shutdown signal received, stopping server...");
}
