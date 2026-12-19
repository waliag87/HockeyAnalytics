//! Loading several seasons of history from every source, one season at a time.
//!
//! Each source season is a job in the database. A run loads every job not yet done,
//! newest season first; a job that fails is recorded and the run moves on, and a run
//! that stops part way picks up where it left off next time. Sources run side by
//! side: the HTTP client keeps each site's own pace, so Natural Stat Trick's
//! four-minute spacing never holds up MoneyPuck.

use std::fmt;

use futures_util::future::join_all;
use iceplot_core::Season;
use iceplot_db::{BackfillJob, Db, JobStatus};
use iceplot_sources::{Fetch, SourceKind, games};

use crate::refresh;

/// What to load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub sources: Vec<SourceKind>,
    /// Oldest first or in any order; jobs run newest first.
    pub seasons: Vec<Season>,
    /// Load seasons already done again.
    pub again: bool,
}

impl Plan {
    /// Every season from `from` to `to`, both included.
    pub fn seasons_between(from: Season, to: Season) -> Vec<Season> {
        (from.start_year()..=to.start_year())
            .filter_map(|year| Season::new(year).ok())
            .collect()
    }
}

/// How a run went, per source.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub loaded: Vec<(SourceKind, Season, usize)>,
    pub failed: Vec<(SourceKind, Season, String)>,
}

impl Outcome {
    pub fn is_success(&self) -> bool {
        self.failed.is_empty()
    }
}

/// Runs every job of the plan that is not done yet.
pub async fn run<F: Fetch>(fetch: &F, db: &Db, plan: &Plan) -> anyhow::Result<Outcome> {
    for &source in &plan.sources {
        db.plan_backfill(source.id(), &plan.seasons, plan.again)
            .await?;
    }
    let results = join_all(
        plan.sources
            .iter()
            .map(|&source| run_source(fetch, db, source, &plan.seasons)),
    )
    .await;
    let mut outcome = Outcome::default();
    for result in results {
        let one = result?;
        outcome.loaded.extend(one.loaded);
        outcome.failed.extend(one.failed);
    }
    Ok(outcome)
}

async fn run_source<F: Fetch>(
    fetch: &F,
    db: &Db,
    source: SourceKind,
    seasons: &[Season],
) -> anyhow::Result<Outcome> {
    let mut outcome = Outcome::default();
    let todo = db.backfill_todo(source.id(), seasons).await?;
    tracing::info!(source = source.id(), seasons = ?todo.iter().map(|s| s.start_year()).collect::<Vec<_>>(), "backfill queue");
    for season in todo {
        db.start_backfill_job(source.id(), season).await?;
        tracing::info!(source = source.id(), %season, "loading");
        match load(fetch, db, source, season).await {
            Ok(rows) => {
                db.finish_backfill_job(source.id(), season, rows).await?;
                tracing::info!(source = source.id(), %season, rows, "loaded");
                outcome.loaded.push((source, season, rows));
            }
            Err(error) => {
                let message = format!("{error:#}");
                db.fail_backfill_job(source.id(), season, &message).await?;
                tracing::error!(source = source.id(), %season, error = %message, "season failed; moving on");
                outcome.failed.push((source, season, message));
            }
        }
    }
    Ok(outcome)
}

/// Loads one source season and returns the rows written.
async fn load<F: Fetch>(
    fetch: &F,
    db: &Db,
    source: SourceKind,
    season: Season,
) -> anyhow::Result<usize> {
    match source {
        // Game by game, per game type with skater lines; season totals are derived.
        SourceKind::MoneyPuck => {
            let mut rows = 0;
            for batch in games::moneypuck_season(fetch, season).await? {
                let report = db.write_games(source.id(), &batch).await?;
                tracing::info!(
                    %season,
                    game_type = batch.game_type.id(),
                    games = report.games,
                    skater_rows = report.skater_rows,
                    team_rows = report.team_rows,
                    "game logs stored"
                );
                rows += report.skater_rows + report.team_rows;
            }
            Ok(rows)
        }
        // Natural Stat Trick publishes regular-season totals.
        SourceKind::NaturalStatTrick => {
            let report = refresh::ingest(fetch, db, season, source).await?;
            Ok(report.skater_rows + report.team_rows)
        }
    }
}

/// The jobs as a table for people, one line each.
#[derive(Debug)]
pub struct StatusTable<'a>(pub &'a [BackfillJob]);

impl fmt::Display for StatusTable<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return writeln!(
                f,
                "No backfill has been planned yet. Run `iceplot backfill`."
            );
        }
        writeln!(
            f,
            "{:<10} {:<8} {:<8} {:>8} {:>10}  {:<17} note",
            "source", "season", "status", "attempts", "rows", "finished (UTC)"
        )?;
        for job in self.0 {
            let rows = job.rows_written.map(|r| r.to_string()).unwrap_or_default();
            let finished = job
                .finished_at
                .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default();
            let note = match job.status {
                JobStatus::Failed => job.error.as_deref().unwrap_or_default(),
                _ => "",
            };
            writeln!(
                f,
                "{:<10} {:<8} {:<8} {:>8} {:>10}  {:<17} {}",
                job.source,
                job.season.label(),
                job.status.label(),
                job.attempts,
                rows,
                finished,
                note
            )?;
        }
        Ok(())
    }
}
