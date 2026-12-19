//! PostgreSQL storage for Iceplot.
//!
//! The database is the source of truth for statistics; the server reads from it
//! and ingest jobs write to it. The schema (see `migrations/`) is independent of
//! any one data source:
//!
//! * statistics are raw counts, so any span of games aggregates correctly;
//! * every row names its source, and sources are never mixed in one chart;
//! * counts are kept per game when a source publishes game logs (season totals are
//!   then derived from them) and per season otherwise;
//! * every write belongs to an [ingest run](Db::version), which also versions the data
//!   for caches.
//!
//! Reads return the domain's [`SeasonSnapshot`], so the analytics in `iceplot-core`
//! work unchanged whether a chart covers a full season or a span of dates.

mod backfill;
mod cells;
mod columns;
mod error;
mod migrate;
mod read;
#[cfg(feature = "testing")]
pub mod testing;
mod write;

use std::time::Duration;

use chrono::{DateTime, Utc};
use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod, Runtime};
use iceplot_core::{DateRange, GameType, Season, Situation};
use tokio_postgres::NoTls;

pub use backfill::{BackfillJob, JobStatus};
pub use error::DbError;
pub use iceplot_core::SeasonSnapshot;
pub use migrate::{MIGRATIONS, Migration, fingerprint};
/// The driver, for modules that query their own tables through [`Db::client`].
pub use tokio_postgres;
pub use write::{Decision, Game, GameLogs, SkaterGame, TeamGame, WriteReport};

/// A pool of connections to the Iceplot database. Cheap to clone.
#[derive(Clone)]
pub struct Db {
    pool: Pool,
}

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let status = self.pool.status();
        f.debug_struct("Db")
            .field("size", &status.size)
            .field("available", &status.available)
            .finish()
    }
}

/// How long a request waits for a free connection before failing.
const WAIT_TIMEOUT: Duration = Duration::from_secs(5);
/// How long opening a new connection may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

impl Db {
    /// Connects to `url` (`postgres://user:password@host:port/database`), with at
    /// most `max_connections` open at once. Connections open lazily.
    pub fn connect(url: &str, max_connections: usize) -> Result<Self, DbError> {
        let config: tokio_postgres::Config =
            url.parse().map_err(|e| DbError::Config(format!("{e}")))?;
        Self::connect_with(config, max_connections)
    }

    pub fn connect_with(
        mut config: tokio_postgres::Config,
        max_connections: usize,
    ) -> Result<Self, DbError> {
        if config.get_application_name().is_none() {
            config.application_name("iceplot");
        }
        config.connect_timeout(CONNECT_TIMEOUT);
        let manager = Manager::from_config(
            config,
            NoTls,
            ManagerConfig {
                recycling_method: RecyclingMethod::Fast,
            },
        );
        let pool = Pool::builder(manager)
            .max_size(max_connections.max(1))
            .runtime(Runtime::Tokio1)
            .wait_timeout(Some(WAIT_TIMEOUT))
            .create_timeout(Some(CONNECT_TIMEOUT))
            .build()
            .map_err(|e| DbError::Config(e.to_string()))?;
        Ok(Self { pool })
    }

    /// Checks that the database answers. For health checks.
    pub async fn ping(&self) -> Result<(), DbError> {
        self.pool.get().await?.simple_query("SELECT 1").await?;
        Ok(())
    }

    /// A pooled connection, for modules that keep their own tables in this database
    /// (accounts). It returns to the pool when dropped.
    pub async fn client(&self) -> Result<Client, DbError> {
        Ok(self.pool.get().await?)
    }
}

/// A pooled connection: dereferences to [`tokio_postgres::Client`].
pub type Client = deadpool_postgres::Object;

/// A source of statistics, such as MoneyPuck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub url: String,
    /// Lower ranks answer requests that do not name a source.
    pub rank: i16,
}

/// The granularity a source's statistics are stored at for a season.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grain {
    /// Game logs, with season totals derived from them. Date ranges work.
    Game,
    /// Season totals only.
    Season,
}

impl Grain {
    const fn id(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Season => "season",
        }
    }
}

/// What one source has loaded for one season.
#[derive(Debug, Clone, PartialEq)]
pub struct Coverage {
    pub source: String,
    pub season: Season,
    pub game_type: GameType,
    pub grain: Grain,
    pub situations: Vec<Situation>,
    pub skater_rows: u32,
    pub team_rows: u32,
    /// First and last game dates, for game logs.
    pub games: Option<DateRange>,
    pub updated_at: DateTime<Utc>,
}

/// Identifies the state of the data: it changes whenever an ingest run succeeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DataVersion {
    /// The newest successful ingest run, or 0 when nothing has been loaded.
    pub run: i64,
    pub updated_at: Option<DateTime<Utc>>,
}

/// Which statistics a snapshot holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SnapshotKey {
    pub source: String,
    pub season: Season,
    pub game_type: GameType,
    /// Only games on these dates; `None` for the whole season.
    pub dates: Option<DateRange>,
}
