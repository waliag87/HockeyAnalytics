//! `iceplot`: serve the API (and front end) or ingest seasons from public sources.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use clap::{Parser, Subcommand};
use iceplot_core::Season;
use iceplot_server::refresh::{self, RefreshConfig};
use iceplot_server::store::load_dir;
use iceplot_server::{AppConfig, AppState, Store, router};
use iceplot_sources::{PoliteClient, PoliteClientConfig, SourceKind};
use tracing_subscriber::EnvFilter;

#[derive(Debug, Parser)]
#[command(
    name = "iceplot",
    version,
    about = "Hockey chart builder: API server and data ingest"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Serve the HTTP API and, optionally, the built front end.
    Serve {
        #[arg(long, env = "ICEPLOT_ADDR", default_value = "127.0.0.1:8080")]
        addr: SocketAddr,
        #[arg(long, env = "ICEPLOT_DATA_DIR", default_value = "data")]
        data_dir: PathBuf,
        /// Directory containing the built front end (`frontend/dist`).
        #[arg(long, env = "ICEPLOT_STATIC_DIR")]
        static_dir: Option<PathBuf>,
        /// Re-ingest the newest loaded season every N hours. Off when omitted.
        #[arg(long, env = "ICEPLOT_REFRESH_HOURS")]
        refresh_hours: Option<u64>,
        #[arg(long, env = "ICEPLOT_SOURCE", default_value = "moneypuck")]
        source: SourceKind,
        #[arg(long, env = "ICEPLOT_CACHE_DIR")]
        cache_dir: Option<PathBuf>,
    },
    /// Download seasons and write snapshot files.
    Ingest {
        /// Seasons by starting year (e.g. 2024 for 2024–25). Repeatable.
        #[arg(long = "season", required = true, num_args = 1..)]
        seasons: Vec<Season>,
        #[arg(long, default_value = "moneypuck")]
        source: SourceKind,
        #[arg(long, env = "ICEPLOT_DATA_DIR", default_value = "data")]
        data_dir: PathBuf,
        /// Cache raw downloads here so re-runs are kind to the source sites.
        #[arg(long, env = "ICEPLOT_CACHE_DIR")]
        cache_dir: Option<PathBuf>,
    },
}

fn client(cache_dir: Option<PathBuf>) -> anyhow::Result<PoliteClient> {
    PoliteClient::new(PoliteClientConfig {
        cache_dir,
        ..PoliteClientConfig::default()
    })
    .context("building HTTP client")
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,iceplot=debug"));
    let builder = tracing_subscriber::fmt().with_env_filter(filter);
    if std::env::var("ICEPLOT_LOG_JSON").is_ok_and(|v| v == "1") {
        builder.json().init();
    } else {
        builder.init();
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! { () = ctrl_c => {}, () = terminate => {} }
    tracing::info!("shutting down");
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();
    match Cli::parse().command {
        Command::Serve {
            addr,
            data_dir,
            static_dir,
            refresh_hours,
            source,
            cache_dir,
        } => {
            let dataset = load_dir(&data_dir)?;
            if dataset.is_empty() {
                tracing::warn!(dir = %data_dir.display(), "no snapshots found; run `iceplot ingest --season 2025`");
            }
            let newest = dataset.latest().map(|s| s.season);
            let store = Store::new(dataset);
            if let (Some(hours), Some(season)) = (refresh_hours, newest) {
                let config = RefreshConfig {
                    seasons: vec![season],
                    source,
                    every: Duration::from_secs(hours.max(1) * 3600),
                    data_dir: data_dir.clone(),
                };
                tokio::spawn(refresh::run(client(cache_dir)?, store.clone(), config));
            }
            let app = router(
                AppState { store },
                &AppConfig {
                    static_dir,
                    ..AppConfig::default()
                },
            );
            let listener = tokio::net::TcpListener::bind(addr)
                .await
                .with_context(|| format!("binding {addr}"))?;
            tracing::info!(%addr, "listening");
            axum::serve(listener, app)
                .with_graceful_shutdown(shutdown_signal())
                .await?;
        }
        Command::Ingest {
            seasons,
            source,
            data_dir,
            cache_dir,
        } => {
            let fetch = client(cache_dir)?;
            for season in seasons {
                let (path, snapshot) = refresh::ingest_to_disk(&fetch, season, source, &data_dir)
                    .await
                    .with_context(|| format!("ingesting {season}"))?;
                tracing::info!(
                    %season,
                    path = %path.display(),
                    skaters = snapshot.skaters.len(),
                    teams = snapshot.teams.len(),
                    "wrote snapshot"
                );
            }
        }
    }
    Ok(())
}
