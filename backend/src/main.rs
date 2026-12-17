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

use tracing::info;
use tracing_subscriber::EnvFilter;

use crate::config::AppConfig;
use crate::db::Db;
use crate::metacritic::MetacriticJobManager;
use crate::routes::{build_app, AppState};
use crate::steam::SteamClient;

#[tokio::main]
async fn main() {
    let config = Arc::new(AppConfig::from_env());

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,steam_metacritic_backend=debug")),
        )
        .init();

    let db = Db::connect(&config.database_path)
        .await
        .expect("Failed to connect SQLite database");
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
