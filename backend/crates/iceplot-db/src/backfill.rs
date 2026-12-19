//! Tracking a backfill: which source seasons are loaded, waiting or failed.

use chrono::{DateTime, Utc};
use iceplot_core::Season;
use tokio_postgres::types::ToSql;

use crate::{Db, DbError};

/// Where a season's backfill stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobStatus {
    Pending,
    Running,
    Done,
    Failed,
}

impl JobStatus {
    fn parse(raw: &str) -> Result<Self, DbError> {
        match raw {
            "pending" => Ok(Self::Pending),
            "running" => Ok(Self::Running),
            "done" => Ok(Self::Done),
            "failed" => Ok(Self::Failed),
            other => Err(DbError::Invalid(format!(
                "unknown backfill status `{other}`"
            ))),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Pending => "waiting",
            Self::Running => "running",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }
}

/// One source season of a backfill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackfillJob {
    pub source: String,
    pub season: Season,
    pub status: JobStatus,
    pub attempts: u16,
    pub finished_at: Option<DateTime<Utc>>,
    pub rows_written: Option<u32>,
    pub error: Option<String>,
}

fn year(season: Season) -> i16 {
    i16::try_from(season.start_year()).unwrap_or(i16::MAX)
}

impl Db {
    /// Adds a job for each season the source does not have one for. With `again`,
    /// seasons already done are queued again, to reload them.
    pub async fn plan_backfill(
        &self,
        source: &str,
        seasons: &[Season],
        again: bool,
    ) -> Result<(), DbError> {
        let years: Vec<i16> = seasons.iter().copied().map(year).collect();
        let client = self.client().await?;
        client
            .execute(
                "INSERT INTO backfill_jobs (source_id, season)
                 SELECT $1::text, s FROM unnest($2::int2[]) AS s
                 ON CONFLICT DO NOTHING",
                &[&source, &years],
            )
            .await?;
        if again {
            client
                .execute(
                    "UPDATE backfill_jobs
                     SET status = 'pending', started_at = NULL, finished_at = NULL,
                         rows_written = NULL, error = NULL
                     WHERE source_id = $1::text AND season = ANY($2::int2[]) AND status = 'done'",
                    &[&source, &years],
                )
                .await?;
        }
        Ok(())
    }

    /// The source's seasons among `seasons` still to load, newest first. A job left
    /// `running` by a run that stopped is included: its load never committed.
    pub async fn backfill_todo(
        &self,
        source: &str,
        seasons: &[Season],
    ) -> Result<Vec<Season>, DbError> {
        let years: Vec<i16> = seasons.iter().copied().map(year).collect();
        let rows = self
            .client()
            .await?
            .query(
                "SELECT season FROM backfill_jobs
                 WHERE source_id = $1::text AND season = ANY($2::int2[]) AND status <> 'done'
                 ORDER BY season DESC",
                &[&source, &years],
            )
            .await?;
        rows.iter()
            .map(|row| {
                let raw: i16 = row.get(0);
                u16::try_from(raw)
                    .ok()
                    .and_then(|y| Season::new(y).ok())
                    .ok_or_else(|| DbError::Invalid(format!("bad season {raw} in backfill_jobs")))
            })
            .collect()
    }

    pub async fn start_backfill_job(&self, source: &str, season: Season) -> Result<(), DbError> {
        self.update_job(
            "UPDATE backfill_jobs
             SET status = 'running', attempts = attempts + 1, started_at = now(),
                 finished_at = NULL, rows_written = NULL, error = NULL
             WHERE source_id = $1::text AND season = $2::int2",
            source,
            season,
            &[&source, &year(season)],
        )
        .await
    }

    pub async fn finish_backfill_job(
        &self,
        source: &str,
        season: Season,
        rows_written: usize,
    ) -> Result<(), DbError> {
        let rows = i32::try_from(rows_written).unwrap_or(i32::MAX);
        self.update_job(
            "UPDATE backfill_jobs
             SET status = 'done', finished_at = now(), rows_written = $3::int4
             WHERE source_id = $1::text AND season = $2::int2",
            source,
            season,
            &[&source, &year(season), &rows],
        )
        .await
    }

    pub async fn fail_backfill_job(
        &self,
        source: &str,
        season: Season,
        error: &str,
    ) -> Result<(), DbError> {
        self.update_job(
            "UPDATE backfill_jobs SET status = 'failed', finished_at = now(), error = $3::text
             WHERE source_id = $1::text AND season = $2::int2",
            source,
            season,
            &[&source, &year(season), &error],
        )
        .await
    }

    /// Runs an update on one job; `params` start with its source and season.
    async fn update_job(
        &self,
        sql: &str,
        source: &str,
        season: Season,
        params: &[&(dyn ToSql + Sync)],
    ) -> Result<(), DbError> {
        let changed = self.client().await?.execute(sql, params).await?;
        if changed == 0 {
            return Err(DbError::Invalid(format!(
                "no backfill job for {source} {season}; plan it first"
            )));
        }
        Ok(())
    }

    /// Every backfill job, by source and newest season first.
    pub async fn backfill_jobs(&self) -> Result<Vec<BackfillJob>, DbError> {
        let rows = self
            .client()
            .await?
            .query(
                "SELECT source_id, season, status, attempts, finished_at, rows_written, error
                 FROM backfill_jobs ORDER BY source_id, season DESC",
                &[],
            )
            .await?;
        rows.iter()
            .map(|row| {
                let raw: i16 = row.get(1);
                let season = u16::try_from(raw)
                    .ok()
                    .and_then(|y| Season::new(y).ok())
                    .ok_or_else(|| {
                        DbError::Invalid(format!("bad season {raw} in backfill_jobs"))
                    })?;
                let attempts: i16 = row.get(3);
                let rows_written: Option<i32> = row.get(5);
                Ok(BackfillJob {
                    source: row.get(0),
                    season,
                    status: JobStatus::parse(row.get(2))?,
                    attempts: u16::try_from(attempts).unwrap_or_default(),
                    finished_at: row.get(4),
                    rows_written: rows_written.and_then(|r| u32::try_from(r).ok()),
                    error: row.get(6),
                })
            })
            .collect()
    }
}
