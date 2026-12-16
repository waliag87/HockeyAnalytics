//! Fetching new data: used by `iceplot ingest` and by the server's periodic refresh.

use std::time::Duration;

use chrono::Utc;
use iceplot_core::{GameType, Season};
use iceplot_db::{Db, WriteReport};
use iceplot_sources::{Fetch, SourceKind, ingest_season};

use crate::Stats;

/// Downloads one season's totals and stores them, replacing that source's previous
/// load of the season.
pub async fn ingest<F: Fetch>(
    fetch: &F,
    db: &Db,
    season: Season,
    source: SourceKind,
) -> anyhow::Result<WriteReport> {
    let snapshot = ingest_season(fetch, season, source, Utc::now()).await?;
    Ok(db
        .write_season(source.id(), GameType::Regular, &snapshot)
        .await?)
}

#[derive(Debug, Clone)]
pub struct RefreshConfig {
    pub seasons: Vec<Season>,
    pub source: SourceKind,
    pub every: Duration,
}

/// Re-ingests the configured seasons forever. Failures are logged and retried at the
/// next tick; the previous data keeps serving.
pub async fn run<F: Fetch>(fetch: F, stats: Stats, config: RefreshConfig) {
    let mut ticker = tokio::time::interval(config.every);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticker.tick().await; // The first tick fires immediately; data was just loaded.
    loop {
        ticker.tick().await;
        for &season in &config.seasons {
            match ingest(&fetch, stats.db(), season, config.source).await {
                Ok(report) => {
                    tracing::info!(%season, run = report.run, skaters = report.skater_rows, "refreshed");
                    stats.invalidate();
                }
                Err(error) => {
                    tracing::error!(%season, %error, "refresh failed; keeping previous data");
                }
            }
        }
    }
}
