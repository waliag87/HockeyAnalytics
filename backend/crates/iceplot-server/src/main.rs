//! `iceplot`: serve the API (and front end), or load statistics into the database.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use clap::{Parser, Subcommand};
use iceplot_core::Season;
use iceplot_core::snapshot::SNAPSHOT_FORMAT;
use iceplot_core::{GameType, SeasonSnapshot};
use iceplot_db::Db;
use iceplot_server::accounts::{Accounts, AccountsConfig};
use iceplot_server::backfill;
use iceplot_server::google::{Endpoints, Google, GoogleConfig};
use iceplot_server::refresh::{self, RefreshConfig};
use iceplot_server::session::{AuthState, CookiePolicy, DEFAULT_CLIENT_ATTEMPTS};
use iceplot_server::{AppConfig, AppState, Stats, router};
use iceplot_sources::{Fetch, PoliteClient, PoliteClientConfig, SavedPages, SourceKind, nst};
use tracing_subscriber::EnvFilter;
use url::Url;

#[derive(Debug, Parser)]
#[command(
    name = "iceplot",
    version,
    about = "Hockey chart builder: API server and data ingest"
)]
struct Cli {
    /// PostgreSQL connection string for the statistics database.
    #[arg(
        long,
        env = "DATABASE_URL",
        global = true,
        default_value = "postgres://iceplot:iceplot@127.0.0.1:5432/iceplot",
        hide_default_value = true
    )]
    database_url: String,
    /// Most database connections to hold open.
    #[arg(
        long,
        env = "ICEPLOT_DATABASE_POOL",
        global = true,
        default_value_t = 16
    )]
    database_pool: usize,
    #[command(subcommand)]
    command: Command,
}

// Parsed once at startup, so the size of the `serve` variant does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Subcommand)]
enum Command {
    /// Serve the HTTP API and, optionally, the built front end.
    Serve {
        #[arg(long, env = "ICEPLOT_ADDR", default_value = "127.0.0.1:8080")]
        addr: SocketAddr,
        /// Directory containing the built front end (`frontend/dist`).
        #[arg(long, env = "ICEPLOT_STATIC_DIR")]
        static_dir: Option<PathBuf>,
        /// Re-ingest the source's newest loaded season every N hours. Off when omitted.
        #[arg(long, env = "ICEPLOT_REFRESH_HOURS")]
        refresh_hours: Option<u64>,
        #[arg(long, env = "ICEPLOT_SOURCE", default_value = "moneypuck")]
        source: SourceKind,
        #[arg(long, env = "ICEPLOT_CACHE_DIR")]
        cache_dir: Option<PathBuf>,
        /// Send the session and sign-in cookies over plain HTTP too. Only for local
        /// development without HTTPS; never in production.
        #[arg(long, env = "ICEPLOT_INSECURE_COOKIES")]
        insecure_cookies: bool,
        /// Trust the last `X-Forwarded-For` entry as the client address, for rate
        /// limiting. Set this only when a reverse proxy sits in front of the server.
        #[arg(long, env = "ICEPLOT_TRUST_FORWARDED_FOR")]
        trust_forwarded_for: bool,
        /// Sign-in attempts (visits to Google) one client address may make per 15 minutes.
        #[arg(long, env = "ICEPLOT_CLIENT_ATTEMPTS", default_value_t = DEFAULT_CLIENT_ATTEMPTS)]
        client_attempts: u32,
        #[command(flatten)]
        google: GoogleArgs,
    },
    /// Download seasons into the database, replacing the source's earlier loads.
    Ingest {
        /// Seasons by starting year (e.g. 2024 for 2024–25). Repeatable.
        #[arg(long = "season", required = true, num_args = 1..)]
        seasons: Vec<Season>,
        #[arg(long, default_value = "moneypuck")]
        source: SourceKind,
        /// Cache raw downloads here so re-runs are kind to the source sites.
        #[arg(long, env = "ICEPLOT_CACHE_DIR")]
        cache_dir: Option<PathBuf>,
        /// Read Natural Stat Trick tables from pages saved in this folder instead of
        /// requesting them (implies `--source nst`). See `iceplot nst-pages`.
        #[arg(long, value_name = "DIR")]
        nst_pages: Option<PathBuf>,
    },
    /// Load several seasons of history from every source, picking up where an earlier
    /// run stopped. MoneyPuck loads game by game (the regular season; its downloads
    /// hold no playoff skater lines) with results and standings from the NHL;
    /// Natural Stat Trick loads season totals at
    /// the four-minute pace its robots.txt asks for, so it takes hours.
    Backfill(BackfillArgs),
    /// Load season snapshot files (from earlier versions of `iceplot ingest`).
    Import {
        /// Snapshot files, or folders of them (`*.json`).
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Source id the files came from (`moneypuck`, `nst`). Read from each file's
        /// attributions when omitted.
        #[arg(long)]
        source: Option<String>,
    },
    /// Bring the database schema up to date. `serve`, `ingest` and `import` do this
    /// themselves; this is for deploy pipelines that migrate as a separate step.
    Migrate,
    /// List the Natural Stat Trick pages to save for `ingest --nst-pages`, and the
    /// file name each one is read from.
    NstPages {
        /// Season by starting year (e.g. 2024 for 2024–25).
        #[arg(long)]
        season: Season,
    },
}

#[derive(Debug, clap::Args)]
struct BackfillArgs {
    /// First season by starting year. Defaults to five seasons before the current one.
    #[arg(long)]
    from: Option<Season>,
    /// Last season by starting year. Defaults to the current season.
    #[arg(long)]
    to: Option<Season>,
    /// Sources to load, comma separated.
    #[arg(long, value_delimiter = ',', default_value = "moneypuck,nst")]
    sources: Vec<SourceKind>,
    /// Load seasons that are already done again.
    #[arg(long)]
    again: bool,
    /// Show where the backfill stands and exit.
    #[arg(long)]
    status: bool,
    /// Cache raw downloads here so a re-run does not download them again.
    #[arg(long, env = "ICEPLOT_CACHE_DIR")]
    cache_dir: Option<PathBuf>,
}

/// Sign in with Google. Off unless the client id, client secret and public URL are all
/// set; then `/api/v1/auth/google/*` answer `503` and everything else still works.
#[derive(Debug, clap::Args)]
struct GoogleArgs {
    /// OAuth client id from Google Cloud Console (a "Web application" client).
    #[arg(long, env = "ICEPLOT_GOOGLE_CLIENT_ID")]
    google_client_id: Option<String>,
    /// OAuth client secret. Prefer the environment variable to the flag, which other
    /// users of the machine can see in the process list.
    #[arg(long, env = "ICEPLOT_GOOGLE_CLIENT_SECRET", hide_env_values = true)]
    google_client_secret: Option<String>,
    /// Where people reach the site, such as `https://iceplot.example`. Google sends
    /// them back to `<public URL>/api/v1/auth/google/callback`.
    #[arg(long, env = "ICEPLOT_PUBLIC_URL")]
    public_url: Option<String>,
    /// Testing only: the authorization endpoint of a stand-in provider.
    #[arg(long, env = "ICEPLOT_GOOGLE_AUTH_URL", hide = true)]
    google_auth_url: Option<Url>,
    /// Testing only: the token endpoint of a stand-in provider.
    #[arg(long, env = "ICEPLOT_GOOGLE_TOKEN_URL", hide = true)]
    google_token_url: Option<Url>,
    /// Testing only: the signing-key (JWKS) endpoint of a stand-in provider.
    #[arg(long, env = "ICEPLOT_GOOGLE_JWKS_URL", hide = true)]
    google_jwks_url: Option<Url>,
    /// Testing only: the ID-token issuer of a stand-in provider.
    #[arg(long, env = "ICEPLOT_GOOGLE_ISSUER", hide = true)]
    google_issuer: Option<String>,
}

impl GoogleArgs {
    fn into_google(self) -> anyhow::Result<Option<Google>> {
        let given = |value: Option<String>| value.filter(|v| !v.trim().is_empty());
        let (id, secret, public_url) = match (
            given(self.google_client_id),
            given(self.google_client_secret),
            given(self.public_url),
        ) {
            (None, None, _) => {
                tracing::warn!(
                    "Sign in with Google is off: set ICEPLOT_GOOGLE_CLIENT_ID, \
                     ICEPLOT_GOOGLE_CLIENT_SECRET and ICEPLOT_PUBLIC_URL to turn it on"
                );
                return Ok(None);
            }
            (Some(id), Some(secret), Some(public_url)) => (id, secret, public_url),
            _ => anyhow::bail!(
                "Sign in with Google needs all three of ICEPLOT_GOOGLE_CLIENT_ID, \
                 ICEPLOT_GOOGLE_CLIENT_SECRET and ICEPLOT_PUBLIC_URL, and only some are set"
            ),
        };
        let mut endpoints = Endpoints::google()?;
        let overridden = self.google_auth_url.is_some()
            || self.google_token_url.is_some()
            || self.google_jwks_url.is_some()
            || self.google_issuer.is_some();
        if let Some(url) = self.google_auth_url {
            endpoints.authorization = url;
        }
        if let Some(url) = self.google_token_url {
            endpoints.token = url;
        }
        if let Some(url) = self.google_jwks_url {
            endpoints.jwks = url;
        }
        if let Some(issuer) = self.google_issuer {
            endpoints.issuers = vec![issuer];
        }
        if overridden {
            tracing::warn!(
                ?endpoints,
                "Sign in with Google is using test endpoints, not Google"
            );
        }
        let config = GoogleConfig::new(&id, &secret, &public_url, endpoints)?;
        tracing::info!(redirect_uri = %config.redirect_uri, "Sign in with Google is on");
        Ok(Some(Google::new(config)?))
    }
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
    let cli = Cli::parse();
    match cli.command {
        Command::Serve {
            addr,
            static_dir,
            refresh_hours,
            source,
            cache_dir,
            insecure_cookies,
            trust_forwarded_for,
            client_attempts,
            google,
        } => {
            let database = open_db(&cli.database_url, cli.database_pool).await?;
            let stats = Stats::new(database.clone());
            if let Some(hours) = refresh_hours {
                schedule_refresh(&stats, source, hours, cache_dir).await?;
            }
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
            let google = google
                .into_google()
                .context("configuring Sign in with Google")?;
            let accounts = Accounts::new(database, config);
            let mut auth = AuthState {
                trust_forwarded_for,
                ..AuthState::new(accounts, cookie).with_client_attempts(client_attempts)
            };
            if let Some(google) = google {
                auth = auth.with_google(google);
            }
            let app = router(
                AppState { stats, auth },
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
            cache_dir,
            nst_pages,
        } => {
            let db = open_db(&cli.database_url, cli.database_pool).await?;
            let fetch = client(cache_dir)?;
            match nst_pages {
                Some(dir) => {
                    let saved = SavedPages::new(dir, fetch);
                    ingest(&saved, &db, &seasons, SourceKind::NaturalStatTrick).await?;
                }
                None => ingest(&fetch, &db, &seasons, source).await?,
            }
        }
        Command::Backfill(args) => {
            let db = open_db(&cli.database_url, cli.database_pool).await?;
            run_backfill(&db, args).await?;
        }
        Command::Import { paths, source } => {
            let db = open_db(&cli.database_url, cli.database_pool).await?;
            import(&db, &paths, source.as_deref()).await?;
        }
        Command::Migrate => {
            let db = Db::connect(&cli.database_url, 1)?;
            let applied = db.migrate().await?;
            tracing::info!(?applied, "database schema is up to date");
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

/// Loads the seasons from `--from` to `--to` (by default the current season and the
/// five before it) and prints where every job stands; with `--status`, only prints.
async fn run_backfill(db: &Db, args: BackfillArgs) -> anyhow::Result<()> {
    let BackfillArgs {
        from,
        to,
        sources,
        again,
        status,
        cache_dir,
    } = args;
    if status {
        print!("{}", backfill::StatusTable(&db.backfill_jobs().await?));
        return Ok(());
    }
    let to = match to {
        Some(season) => season,
        None => Season::containing(chrono::Utc::now().date_naive())?,
    };
    let from = from.unwrap_or_else(|| to.back(5).unwrap_or(to));
    anyhow::ensure!(from <= to, "--from {from} is after --to {to}");
    let plan = backfill::Plan {
        sources,
        seasons: backfill::Plan::seasons_between(from, to),
        again,
    };
    let fetch = client(cache_dir)?;
    let outcome = backfill::run(&fetch, db, &plan).await?;
    print!("{}", backfill::StatusTable(&db.backfill_jobs().await?));
    anyhow::ensure!(
        outcome.is_success(),
        "{} season(s) failed; run `iceplot backfill` again to retry them",
        outcome.failed.len()
    );
    Ok(())
}

/// Connects to the statistics database and brings its schema up to date.
async fn open_db(url: &str, pool: usize) -> anyhow::Result<Db> {
    let db = Db::connect(url, pool.max(1)).context("reading the database URL")?;
    let applied = db
        .migrate()
        .await
        .context("preparing the statistics database (is PostgreSQL running?)")?;
    if !applied.is_empty() {
        tracing::info!(?applied, "applied database migrations");
    }
    Ok(db)
}

/// Re-ingests the source's newest loaded season every `hours`, in the background.
async fn schedule_refresh(
    stats: &Stats,
    source: SourceKind,
    hours: u64,
    cache_dir: Option<PathBuf>,
) -> anyhow::Result<()> {
    let newest = stats
        .db()
        .coverage()
        .await?
        .into_iter()
        .find(|c| c.source == source.id() && c.game_type == GameType::Regular)
        .map(|c| c.season);
    let Some(season) = newest else {
        tracing::warn!(
            source = source.id(),
            "nothing to refresh: no seasons loaded from this source; run `iceplot ingest`"
        );
        return Ok(());
    };
    let config = RefreshConfig {
        seasons: vec![season],
        source,
        every: Duration::from_secs(hours.max(1) * 3600),
    };
    tokio::spawn(refresh::run(client(cache_dir)?, stats.clone(), config));
    Ok(())
}

async fn ingest<F: Fetch>(
    fetch: &F,
    db: &Db,
    seasons: &[Season],
    source: SourceKind,
) -> anyhow::Result<()> {
    for &season in seasons {
        let report = refresh::ingest(fetch, db, season, source)
            .await
            .with_context(|| format!("ingesting {season}"))?;
        tracing::info!(
            %season,
            source = source.id(),
            run = report.run,
            skaters = report.skater_rows,
            teams = report.team_rows,
            "loaded"
        );
    }
    Ok(())
}

/// Snapshot files named directly, plus every `*.json` file in named folders.
fn snapshot_files(paths: &[PathBuf]) -> anyhow::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            let mut found: Vec<PathBuf> = std::fs::read_dir(path)
                .with_context(|| format!("reading {}", path.display()))?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
                .collect();
            found.sort();
            files.extend(found);
        } else {
            files.push(path.clone());
        }
    }
    Ok(files)
}

async fn import(db: &Db, paths: &[PathBuf], source: Option<&str>) -> anyhow::Result<()> {
    let sources = db.sources().await?;
    for path in snapshot_files(paths)? {
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        let snapshot: SeasonSnapshot = serde_json::from_str(&text)
            .with_context(|| format!("{} is not a season snapshot", path.display()))?;
        anyhow::ensure!(
            snapshot.format == SNAPSHOT_FORMAT,
            "{} uses snapshot format {}; this build reads format {SNAPSHOT_FORMAT}",
            path.display(),
            snapshot.format
        );
        // The statistics source is the file's first attribution; standings sources
        // (NHL.com) come after it.
        let id = match source {
            Some(id) => id.to_owned(),
            None => snapshot
                .sources
                .first()
                .and_then(|a| sources.iter().find(|s| s.url == a.url))
                .map(|s| s.id.clone())
                .with_context(|| {
                    format!(
                        "{}: cannot tell which source it came from; pass --source",
                        path.display()
                    )
                })?,
        };
        let report = db
            .write_season(&id, GameType::Regular, &snapshot)
            .await
            .with_context(|| format!("importing {}", path.display()))?;
        tracing::info!(
            file = %path.display(),
            season = %snapshot.season,
            source = id,
            run = report.run,
            skaters = report.skater_rows,
            "imported"
        );
    }
    Ok(())
}
