//! The persisted unit of data: everything known about one season.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    PlayerId, PlayerInfo, Season, Situation, SkaterStats, Standings, TeamCode, TeamInfo, TeamStats,
};

/// Format version of [`SeasonSnapshot`] files. Bump on breaking changes.
pub const SNAPSHOT_FORMAT: u32 = 1;

/// Where a number came from, shown as a credit on every chart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceAttribution {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkaterRecord {
    pub player: PlayerInfo,
    pub situation: Situation,
    pub stats: SkaterStats,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeamRecord {
    pub team: TeamCode,
    pub situation: Situation,
    pub stats: TeamStats,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeamSeason {
    pub info: TeamInfo,
    pub standings: Option<Standings>,
}

/// All statistics for one season, as produced by an ingest run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeasonSnapshot {
    pub format: u32,
    pub season: Season,
    pub generated_at: DateTime<Utc>,
    pub sources: Vec<SourceAttribution>,
    pub teams: Vec<TeamSeason>,
    pub skaters: Vec<SkaterRecord>,
    pub team_stats: Vec<TeamRecord>,
}

impl SeasonSnapshot {
    pub fn skaters_in(&self, situation: Situation) -> impl Iterator<Item = &SkaterRecord> {
        self.skaters
            .iter()
            .filter(move |r| r.situation == situation)
    }

    pub fn team_stats_in(&self, situation: Situation) -> impl Iterator<Item = &TeamRecord> {
        self.team_stats
            .iter()
            .filter(move |r| r.situation == situation)
    }

    pub fn skater(&self, id: PlayerId, situation: Situation) -> Option<&SkaterRecord> {
        self.skaters_in(situation).find(|r| r.player.id == id)
    }

    pub fn team(&self, code: TeamCode) -> Option<&TeamSeason> {
        self.teams.iter().find(|t| t.info.code == code)
    }

    /// Situations that have at least one skater record, in display order.
    pub fn situations(&self) -> Vec<Situation> {
        Situation::ALL
            .into_iter()
            .filter(|s| self.skaters.iter().any(|r| r.situation == *s))
            .collect()
    }
}

/// Every loaded season, keyed by season.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dataset {
    seasons: BTreeMap<Season, SeasonSnapshot>,
}

impl Dataset {
    pub fn new(snapshots: impl IntoIterator<Item = SeasonSnapshot>) -> Self {
        Self {
            seasons: snapshots.into_iter().map(|s| (s.season, s)).collect(),
        }
    }

    pub fn get(&self, season: Season) -> Option<&SeasonSnapshot> {
        self.seasons.get(&season)
    }

    pub fn latest(&self) -> Option<&SeasonSnapshot> {
        self.seasons.values().next_back()
    }

    /// Seasons, newest first.
    pub fn seasons(&self) -> impl Iterator<Item = &SeasonSnapshot> {
        self.seasons.values().rev()
    }

    pub fn is_empty(&self) -> bool {
        self.seasons.is_empty()
    }

    /// Replaces (or adds) one season.
    pub fn upsert(&mut self, snapshot: SeasonSnapshot) {
        self.seasons.insert(snapshot.season, snapshot);
    }

    /// The most recent generation time across seasons.
    pub fn updated_at(&self) -> Option<DateTime<Utc>> {
        self.seasons.values().map(|s| s.generated_at).max()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty(year: u16, hour: u32) -> SeasonSnapshot {
        SeasonSnapshot {
            format: SNAPSHOT_FORMAT,
            season: Season::new(year).unwrap(),
            generated_at: DateTime::from_timestamp(i64::from(hour) * 3600, 0).unwrap(),
            sources: vec![],
            teams: vec![],
            skaters: vec![],
            team_stats: vec![],
        }
    }

    #[test]
    fn dataset_orders_seasons_newest_first() {
        let mut data = Dataset::new([empty(2022, 1), empty(2024, 2)]);
        data.upsert(empty(2023, 5));
        let years: Vec<u16> = data.seasons().map(|s| s.season.start_year()).collect();
        assert_eq!(years, vec![2024, 2023, 2022]);
        assert_eq!(data.latest().unwrap().season.start_year(), 2024);
        assert_eq!(data.updated_at(), DateTime::from_timestamp(5 * 3600, 0));
        assert!(!data.is_empty());
    }
}
