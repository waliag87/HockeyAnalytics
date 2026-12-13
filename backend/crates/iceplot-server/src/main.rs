//! `iceplot`: serve the API (and front end) or ingest seasons from public sources.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context;
use clap::{Parser, Subcommand};
use iceplot_core::Season;
use iceplot_server::accounts::{Accounts, AccountsConfig};
use iceplot_server::refresh::{self, RefreshConfig};
use iceplot_server::session::{AuthState, CookiePolicy, DEFAULT_CLIENT_ATTEMPTS};
use iceplot_server::store::load_dir;
use iceplot_server::{AppConfig, AppState, Store, router};
use iceplot_sources::{Fetch, PoliteClient, PoliteClientConfig, SavedPages, SourceKind, nst};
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
        /// SQLite database for accounts and saved charts.
        /// Defaults to `accounts.sqlite3` inside the data directory.
        #[arg(long, env = "ICEPLOT_DB")]
        db: Option<PathBuf>,
        /// Send the session cookie over plain HTTP too. Only for local development
        /// without HTTPS; never in production.
        #[arg(long, env = "ICEPLOT_INSECURE_COOKIES")]
        insecure_cookies: bool,
        /// Trust the last `X-Forwarded-For` entry as the client address, for rate
        /// limiting. Set this only when a reverse proxy sits in front of the server.
        #[arg(long, env = "ICEPLOT_TRUST_FORWARDED_FOR")]
        trust_forwarded_for: bool,
        /// Sign-in and sign-up attempts one client address may make per 15 minutes.
        #[arg(long, env = "ICEPLOT_CLIENT_ATTEMPTS", default_value_t = DEFAULT_CLIENT_ATTEMPTS)]
        client_attempts: u32,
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
        /// Read Natural Stat Trick tables from pages saved in this folder instead of
        /// requesting them (implies `--source nst`). See `iceplot nst-pages`.
        #[arg(long, value_name = "DIR")]
        nst_pages: Option<PathBuf>,
    },
    /// List the Natural Stat Trick pages to save for `ingest --nst-pages`, and the
    /// file name each one is read from.
    NstPages {
        /// Season by starting year (e.g. 2024 for 2024–25).
        #[arg(long)]
        season: Season,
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
            db,
            insecure_cookies,
            trust_forwarded_for,
            client_attempts,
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
            let db = db.unwrap_or_else(|| data_dir.join("accounts.sqlite3"));
            let config = AccountsConfig::default();
            let cookie = CookiePolicy {
                secure: !insecure_cookies,
                max_age: config.session_ttl,
            };
            if insecure_cookies {
                tracing::warn!(
                    "session cookies will be sent over plain HTTP; use this only for local development"
                );
            }
            let accounts = Accounts::open(&db, config)
                .with_context(|| format!("opening the accounts database {}", db.display()))?;
            let auth = AuthState {
                trust_forwarded_for,
                ..AuthState::new(accounts, cookie).with_client_attempts(client_attempts)
            };
            let app = router(
                AppState { store, auth },
                &AppConfig {
                    static_dir,
                    ..AppConfig::default()
                },
            );
            let listener = tokio::net::TcpListener::bind(addr)
                .await
                .with_context(|| format!("binding {addr}"))?;
            tracing::info!(%addr, "listening");
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(shutdown_signal())
            .await?;
        }
        Command::Ingest {
            seasons,
            source,
            data_dir,
            cache_dir,
            nst_pages,
        } => {
            let fetch = client(cache_dir)?;
            match nst_pages {
                Some(dir) => {
                    let saved = SavedPages::new(dir, fetch);
                    ingest(&saved, &seasons, SourceKind::NaturalStatTrick, &data_dir).await?;
                }
                None => ingest(&fetch, &seasons, source, &data_dir).await?,
            }
        }
        Command::NstPages { season } => {
            println!(
                "Open each page in a browser and save it (HTML only) under the name shown,\n\
                 all in one folder. Then run:\n  iceplot ingest --season {} --nst-pages <folder>\n",
                season.start_year()
            );
            for page in nst::season_pages(season) {
                println!("{}\n  {}\n", page.file_name, page.url);
            }
        }
    }
    Ok(())
}

async fn ingest<F: Fetch>(
    fetch: &F,
    seasons: &[Season],
    source: SourceKind,
    data_dir: &Path,
) -> anyhow::Result<()> {
    for &season in seasons {
        let (path, snapshot) = refresh::ingest_to_disk(fetch, season, source, data_dir)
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
    Ok(())
}
