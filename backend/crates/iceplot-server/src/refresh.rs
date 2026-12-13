//! Fetching new data: used by `iceplot ingest` and by the server's periodic refresh.

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use iceplot_core::Season;
use iceplot_sources::{Fetch, SourceKind, ingest_season};

use crate::Store;
use crate::store::write_snapshot;

/// Ingests one season, writes its snapshot file and returns the path.
pub async fn ingest_to_disk<F: Fetch>(
    fetch: &F,
    season: Season,
    source: SourceKind,
    data_dir: &Path,
) -> anyhow::Result<(PathBuf, iceplot_core::SeasonSnapshot)> {
    let snapshot = ingest_season(fetch, season, source, Utc::now()).await?;
    let path = write_snapshot(data_dir, &snapshot)?;
    Ok((path, snapshot))
}

#[derive(Debug, Clone)]
pub struct RefreshConfig {
    pub seasons: Vec<Season>,
    pub source: SourceKind,
    pub every: Duration,
    pub data_dir: PathBuf,
}

/// Re-ingests the configured seasons forever, swapping each into the live store.
/// Failures are logged and retried at the next tick; the previous data keeps serving.
pub async fn run<F: Fetch>(fetch: F, store: Store, config: RefreshConfig) {
    let mut ticker = tokio::time::interval(config.every);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticker.tick().await; // The first tick fires immediately; data was just loaded.
    loop {
        ticker.tick().await;
        for &season in &config.seasons {
            match ingest_to_disk(&fetch, season, config.source, &config.data_dir).await {
                Ok((path, snapshot)) => {
                    tracing::info!(%season, path = %path.display(), skaters = snapshot.skaters.len(), "refreshed");
                    store.upsert(&snapshot);
                }
                Err(error) => {
                    tracing::error!(%season, %error, "refresh failed; keeping previous data");
                }
            }
        }
    }
}
