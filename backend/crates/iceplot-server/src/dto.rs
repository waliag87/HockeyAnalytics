//! Response bodies. Kept separate from domain types so the wire format is explicit
//! and stable even if internals change.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use iceplot_core::analytics::Summary;
use iceplot_core::query::{CardEntry, SkaterCard};
use iceplot_core::{
    DateRange, MetricDef, PlayerInfo, Polarity, Season, SeasonSnapshot, Situation,
    SourceAttribution, TeamInfo, Unit,
};
use iceplot_db::{Coverage, Source};
use serde::Serialize;

/// Rounds for transport: values to 4 decimals, percentiles to 1.
pub fn round(value: f64, decimals: i32) -> f64 {
    let factor = 10f64.powi(decimals);
    (value * factor).round() / factor
}

#[derive(Debug, Serialize)]
pub struct Health {
    pub status: &'static str,
    pub seasons: usize,
    pub updated_at: Option<DateTime<Utc>>,
    /// Identifies the loaded data; it changes whenever a load succeeds.
    pub data_version: i64,
}

#[derive(Debug, Serialize)]
pub struct SituationDto {
    pub id: Situation,
    pub label: &'static str,
}

impl From<Situation> for SituationDto {
    fn from(s: Situation) -> Self {
        Self {
            id: s,
            label: s.label(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SeasonDto {
    pub id: Season,
    pub label: String,
    pub generated_at: DateTime<Utc>,
    pub situations: Vec<Situation>,
    pub sources: Vec<SourceAttribution>,
    pub skaters: usize,
    /// A sensible default ice-time minimum (minutes) per situation: a quarter of the
    /// heaviest workload, rounded to 10. Scales with how far the season has progressed.
    pub suggested_min_toi: BTreeMap<Situation, f64>,
    /// The source these figures come from: the best-ranked one with data.
    pub source: String,
    /// Every source with data for the season, best-ranked first. Pass one as
    /// `source` to read it instead.
    pub available_sources: Vec<SourceOptionDto>,
}

#[derive(Debug, Serialize)]
pub struct SourceOptionDto {
    pub id: String,
    pub name: String,
    /// First and last game dates, when the source has game logs (so `from` and `to`
    /// work); absent for season totals only.
    pub game_dates: Option<DateRange>,
}

/// A quarter of the largest ice time in the situation, rounded to the nearest 10 minutes.
pub fn suggested_min_toi(snapshot: &SeasonSnapshot, situation: Situation) -> f64 {
    let max = snapshot
        .skaters_in(situation)
        .map(|r| r.stats.toi_seconds / 60.0)
        .fold(0.0, f64::max);
    (max * 0.25 / 10.0).round() * 10.0
}

impl SeasonDto {
    /// Describes `s`, read from the first of `available` (what each source has for
    /// the season, best-ranked first).
    pub fn new(s: &SeasonSnapshot, available: &[&Coverage], sources: &[Source]) -> Self {
        let mut ids: Vec<_> = s.skaters.iter().map(|r| r.player.id).collect();
        ids.sort_unstable();
        ids.dedup();
        Self {
            id: s.season,
            label: s.season.label(),
            generated_at: s.generated_at,
            situations: s.situations(),
            sources: s.sources.clone(),
            skaters: ids.len(),
            suggested_min_toi: s
                .situations()
                .into_iter()
                .map(|sit| (sit, suggested_min_toi(s, sit)))
                .collect(),
            source: available
                .first()
                .map(|c| c.source.clone())
                .unwrap_or_default(),
            available_sources: available
                .iter()
                .map(|c| SourceOptionDto {
                    id: c.source.clone(),
                    name: sources
                        .iter()
                        .find(|source| source.id == c.source)
                        .map_or_else(|| c.source.clone(), |source| source.name.clone()),
                    game_dates: c.games,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct MetricDto {
    pub id: &'static str,
    pub label: &'static str,
    pub short_label: &'static str,
    pub description: &'static str,
    pub category: iceplot_core::Category,
    pub category_label: &'static str,
    pub unit: Unit,
    pub polarity: Polarity,
    pub precision: u8,
}

impl From<MetricDef> for MetricDto {
    fn from(d: MetricDef) -> Self {
        Self {
            id: d.id,
            label: d.label,
            short_label: d.short_label,
            description: d.description,
            category: d.category,
            category_label: d.category.label(),
            unit: d.unit,
            polarity: d.polarity,
            precision: d.precision,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct MetricCatalog {
    pub skater: Vec<MetricDto>,
    pub team: Vec<MetricDto>,
    pub card_default: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Catalog {
    pub updated_at: Option<DateTime<Utc>>,
    pub seasons: Vec<SeasonDto>,
    pub situations: Vec<SituationDto>,
    pub metrics: MetricCatalog,
    /// Teams of the most recent season.
    pub teams: Vec<TeamInfo>,
}

#[derive(Debug, Serialize)]
pub struct SummaryDto {
    pub count: usize,
    pub mean: f64,
    pub median: f64,
    pub min: f64,
    pub max: f64,
}

impl From<Summary> for SummaryDto {
    fn from(s: Summary) -> Self {
        Self {
            count: s.count,
            mean: round(s.mean, 4),
            median: round(s.median, 4),
            min: round(s.min, 4),
            max: round(s.max, 4),
        }
    }
}

pub type MetricMap<T> = BTreeMap<&'static str, T>;

#[derive(Debug, Serialize)]
pub struct SkaterRowDto<'a> {
    pub player: &'a PlayerInfo,
    pub values: MetricMap<Option<f64>>,
    pub percentiles: MetricMap<Option<f64>>,
}

#[derive(Debug, Serialize)]
pub struct TableMeta {
    pub season: Season,
    pub season_label: String,
    pub situation: Situation,
    pub situation_label: &'static str,
    pub metrics: Vec<&'static str>,
    /// Size of the reference population used for percentiles.
    pub population: usize,
    pub league: MetricMap<Option<SummaryDto>>,
    pub sources: Vec<SourceAttribution>,
}

#[derive(Debug, Serialize)]
pub struct SkaterTableDto<'a> {
    #[serde(flatten)]
    pub meta: TableMeta,
    pub min_toi: f64,
    pub rows: Vec<SkaterRowDto<'a>>,
}

#[derive(Debug, Serialize)]
pub struct TeamRowDto<'a> {
    pub team: &'a TeamInfo,
    pub values: MetricMap<Option<f64>>,
    pub percentiles: MetricMap<Option<f64>>,
}

#[derive(Debug, Serialize)]
pub struct TeamTableDto<'a> {
    #[serde(flatten)]
    pub meta: TableMeta,
    pub rows: Vec<TeamRowDto<'a>>,
}

#[derive(Debug, Serialize)]
pub struct CardMetricDto {
    pub id: &'static str,
    pub value: Option<f64>,
    pub percentile: Option<f64>,
    pub peer_median: Option<f64>,
}

impl From<&CardEntry> for CardMetricDto {
    fn from(e: &CardEntry) -> Self {
        Self {
            id: e.metric.id(),
            value: e.value.map(|v| round(v, 4)),
            percentile: e.percentile.map(|p| round(p, 1)),
            peer_median: e.peer_median.map(|v| round(v, 4)),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CardDto<'a> {
    pub player: &'a PlayerInfo,
    pub team_name: String,
    pub games_played: u32,
    pub toi_minutes: f64,
    pub peer_group: iceplot_core::PositionGroup,
    pub peer_group_label: &'static str,
    pub peers: usize,
    pub meets_minimum: bool,
    pub metrics: Vec<CardMetricDto>,
}

impl<'a> CardDto<'a> {
    pub fn new(card: &SkaterCard<'a>, team_name: String) -> Self {
        Self {
            player: &card.record.player,
            team_name,
            games_played: card.record.stats.games_played,
            toi_minutes: round(card.record.stats.toi_seconds / 60.0, 1),
            peer_group: card.peer_group,
            peer_group_label: card.peer_group.label(),
            peers: card.peers,
            meets_minimum: card.meets_minimum,
            metrics: card.entries.iter().map(CardMetricDto::from).collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CardsDto<'a> {
    pub season: Season,
    pub season_label: String,
    pub situation: Situation,
    pub situation_label: &'static str,
    pub min_toi: f64,
    pub sources: Vec<SourceAttribution>,
    pub cards: Vec<CardDto<'a>>,
}

#[derive(Debug, Serialize)]
pub struct SearchDto<'a> {
    pub season: Season,
    pub results: Vec<&'a PlayerInfo>,
}

#[cfg(test)]
mod tests {
    use super::round;

    #[test]
    fn rounds_half_away_from_zero() {
        assert_eq!(round(1.234_56, 2), 1.23);
        assert_eq!(round(2.5, 0), 3.0);
        assert_eq!(round(-2.5, 0), -3.0);
        assert_eq!(round(54.249_99, 1), 54.2);
    }
}
