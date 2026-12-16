//! Statistics, read from PostgreSQL and cached in memory by data version.
//!
//! Every successful load bumps the database's data version. Requests check it at
//! most once per [`Stats::with_recheck`] interval; when it moves, the catalogue of
//! what is loaded is re-read and every cached snapshot is dropped, so a new load
//! shows up within that interval in every server process, whichever one wrote it.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use iceplot_core::{DateRange, GameType, Season, SeasonSnapshot};
use iceplot_db::{Coverage, DataVersion, Db, Grain, SnapshotKey, Source};
use sha2::{Digest, Sha256};

use crate::ApiError;

/// How long a data version is trusted before the database is asked again.
pub const DEFAULT_RECHECK: Duration = Duration::from_secs(2);
/// Date-range snapshots kept at once; whole seasons are always kept.
const RANGED_ENTRIES: usize = 32;

/// What is loaded, as of one data version.
#[derive(Debug)]
pub struct View {
    pub version: DataVersion,
    /// Strong `ETag` value (quoted) for every response built from this version.
    pub etag: String,
    /// What each source has loaded, newest season first, then by source rank.
    pub coverage: Vec<Coverage>,
    pub sources: Vec<Source>,
}

impl View {
    fn new(version: DataVersion, coverage: Vec<Coverage>, sources: Vec<Source>) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(version.run.to_le_bytes());
        hasher.update(env!("CARGO_PKG_VERSION").as_bytes());
        let etag = hasher
            .finalize()
            .iter()
            .take(8)
            .fold(String::from("\""), |mut tag, byte| {
                // Writing to a String cannot fail.
                let _ = write!(tag, "{byte:02x}");
                tag
            })
            + "\"";
        Self {
            version,
            etag,
            coverage,
            sources,
        }
    }

    /// Seasons with data of `game_type`, newest first.
    pub fn seasons(&self, game_type: GameType) -> Vec<Season> {
        let mut seasons: Vec<Season> = self
            .coverage
            .iter()
            .filter(|c| c.game_type == game_type)
            .map(|c| c.season)
            .collect();
        seasons.dedup();
        seasons
    }

    /// What each source has for one season, best-ranked source first.
    pub fn sources_for(&self, season: Season, game_type: GameType) -> Vec<&Coverage> {
        self.coverage
            .iter()
            .filter(|c| c.season == season && c.game_type == game_type)
            .collect()
    }
}

/// Which statistics a request is about. Every part is optional.
#[derive(Debug, Default, Clone, Copy)]
pub struct Selection<'a> {
    pub season: Option<&'a str>,
    pub source: Option<&'a str>,
    pub game_type: Option<&'a str>,
    pub from: Option<&'a str>,
    pub to: Option<&'a str>,
}

#[derive(Debug)]
struct Cache {
    view: Arc<View>,
    /// When the version was last confirmed; `None` forces a check.
    checked_at: Option<Instant>,
    snapshots: HashMap<SnapshotKey, Arc<SeasonSnapshot>>,
}

/// The statistics the API serves. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Stats {
    db: Db,
    recheck: Duration,
    cache: Arc<Mutex<Option<Cache>>>,
}

impl Stats {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            recheck: DEFAULT_RECHECK,
            cache: Arc::default(),
        }
    }

    /// Sets how long a data version is trusted before it is checked again.
    #[must_use]
    pub fn with_recheck(mut self, recheck: Duration) -> Self {
        self.recheck = recheck;
        self
    }

    pub fn db(&self) -> &Db {
        &self.db
    }

    /// Forgets when the version was last checked, so the next request sees a load
    /// made just now.
    pub fn invalidate(&self) {
        if let Some(cache) = self.lock().as_mut() {
            cache.checked_at = None;
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Cache>> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The current view of what is loaded.
    pub async fn view(&self) -> Result<Arc<View>, ApiError> {
        let known = {
            let cache = self.lock();
            match cache.as_ref() {
                Some(c) if c.checked_at.is_some_and(|t| t.elapsed() < self.recheck) => {
                    return Ok(c.view.clone());
                }
                Some(c) => Some(c.view.version.run),
                None => None,
            }
        };
        let version = self.db.version().await?;
        if known == Some(version.run) {
            let mut cache = self.lock();
            if let Some(c) = cache.as_mut() {
                c.checked_at = Some(Instant::now());
                return Ok(c.view.clone());
            }
        }
        let (coverage, sources) = tokio::try_join!(self.db.coverage(), self.db.sources())?;
        let view = Arc::new(View::new(version, coverage, sources));
        let mut cache = self.lock();
        // Another request may have raced ahead with a newer version; keep the newest.
        let keep_existing = cache
            .as_ref()
            .is_some_and(|c| c.view.version.run > view.version.run);
        if keep_existing {
            if let Some(c) = cache.as_ref() {
                return Ok(c.view.clone());
            }
        }
        let snapshots = match cache.take() {
            Some(c) if c.view.version.run == view.version.run => c.snapshots,
            _ => HashMap::new(),
        };
        *cache = Some(Cache {
            view: view.clone(),
            checked_at: Some(Instant::now()),
            snapshots,
        });
        Ok(view)
    }

    /// Resolves `selection` against `view`: the newest season, the best-ranked source
    /// and the whole season unless the request says otherwise.
    pub fn resolve(view: &View, selection: Selection<'_>) -> Result<SnapshotKey, ApiError> {
        let game_type =
            given(selection.game_type).map_or(Ok(GameType::Regular), str::parse::<GameType>)?;
        let season = match given(selection.season) {
            Some(raw) => raw.parse::<Season>()?,
            None => *view.seasons(game_type).first().ok_or_else(|| {
                if view.coverage.is_empty() {
                    ApiError::Unavailable(
                        "No seasons have been loaded yet. Run `iceplot ingest` to fetch data."
                            .into(),
                    )
                } else {
                    ApiError::NotFound(format!("No {} data has been loaded.", game_type.label()))
                }
            })?,
        };
        let available = view.sources_for(season, game_type);
        if available.is_empty() {
            let seasons: Vec<String> = view.seasons(game_type).iter().map(|s| s.label()).collect();
            return Err(ApiError::NotFound(format!(
                "No {} data for the {season} season. Available: {}.",
                game_type.label(),
                list_or_none(&seasons)
            )));
        }
        let ranged = given(selection.from).is_some() || given(selection.to).is_some();
        let coverage = match given(selection.source) {
            Some(id) => *available.iter().find(|c| c.source == id).ok_or_else(|| {
                let ids: Vec<String> = available.iter().map(|c| c.source.clone()).collect();
                ApiError::NotFound(format!(
                    "No data from `{id}` for the {season} {}. Available: {}.",
                    game_type.label(),
                    list_or_none(&ids)
                ))
            })?,
            // A date range needs game logs: take the best source that has them.
            None if ranged => *available
                .iter()
                .find(|c| c.grain == Grain::Game)
                .ok_or_else(|| no_game_logs(season, game_type))?,
            None => available[0],
        };
        let dates = if ranged {
            let Some(games) = coverage.games else {
                return Err(no_game_logs(season, game_type));
            };
            let from = given(selection.from).map_or(Ok(games.from()), parse_date)?;
            let to = given(selection.to).map_or(Ok(games.to()), parse_date)?;
            Some(DateRange::new(from, to)?)
        } else {
            None
        };
        Ok(SnapshotKey {
            source: coverage.source.clone(),
            season,
            game_type,
            dates,
        })
    }

    /// The statistics for `key` as of `view`.
    pub async fn snapshot(
        &self,
        view: &View,
        key: &SnapshotKey,
    ) -> Result<Arc<SeasonSnapshot>, ApiError> {
        if let Some(found) = self.cached(view, key) {
            return Ok(found);
        }
        let snapshot = self.db.snapshot(key).await?.ok_or_else(|| {
            ApiError::NotFound(format!(
                "No data from `{}` for the {} {}.",
                key.source,
                key.season,
                key.game_type.label()
            ))
        })?;
        let snapshot = Arc::new(snapshot);
        let mut cache = self.lock();
        if let Some(c) = cache
            .as_mut()
            .filter(|c| c.view.version.run == view.version.run)
        {
            if key.dates.is_some() {
                let ranged = c.snapshots.keys().filter(|k| k.dates.is_some()).count();
                if ranged >= RANGED_ENTRIES {
                    c.snapshots.retain(|k, _| k.dates.is_none());
                }
            }
            c.snapshots.insert(key.clone(), snapshot.clone());
        }
        Ok(snapshot)
    }

    fn cached(&self, view: &View, key: &SnapshotKey) -> Option<Arc<SeasonSnapshot>> {
        let cache = self.lock();
        let c = cache.as_ref()?;
        if c.view.version.run != view.version.run {
            return None;
        }
        c.snapshots.get(key).cloned()
    }

    /// Resolves `selection` and loads it: what nearly every data route starts with.
    pub async fn select(
        &self,
        selection: Selection<'_>,
    ) -> Result<(Arc<View>, Arc<SeasonSnapshot>), ApiError> {
        let view = self.view().await?;
        let key = Self::resolve(&view, selection)?;
        let snapshot = self.snapshot(&view, &key).await?;
        Ok((view, snapshot))
    }
}

fn given(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|r| !r.is_empty())
}

fn list_or_none(items: &[String]) -> String {
    if items.is_empty() {
        "none".to_owned()
    } else {
        items.join(", ")
    }
}

fn parse_date(raw: &str) -> Result<chrono::NaiveDate, ApiError> {
    chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .map_err(|_| ApiError::BadRequest(format!("`{raw}` is not a date; use YYYY-MM-DD.")))
}

fn no_game_logs(season: Season, game_type: GameType) -> ApiError {
    ApiError::NotFound(format!(
        "No source has game-by-game data for the {season} {}, so it cannot be split by date.",
        game_type.label()
    ))
}
