//! Read-side analytics: tables with percentiles, player cards and search.
//!
//! Percentiles always compare a subject with a *reference population* (for skaters:
//! everyone in the league at the selected position who meets the ice-time minimum),
//! independently of which rows are displayed. Filtering a table to one team therefore
//! never changes a player's percentile.

use deunicode::deunicode;

use crate::analytics::{Summary, orient, percentile_of, sorted_finite};
use crate::metrics::TeamInputs;
use crate::{
    PlayerId, PlayerInfo, Polarity, PositionFilter, PositionGroup, SeasonSnapshot, Situation,
    SkaterMetric, SkaterRecord, TeamCode, TeamMetric, TeamRecord,
};

/// One row of a table: the subject plus one value and percentile per requested metric.
#[derive(Debug, Clone, PartialEq)]
pub struct Row<'a, T> {
    pub subject: &'a T,
    pub values: Vec<Option<f64>>,
    /// Oriented so that higher is better (see [`orient`]).
    pub percentiles: Vec<Option<f64>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table<'a, T, M> {
    pub metrics: Vec<M>,
    /// Size of the percentile reference population.
    pub population: usize,
    /// League summary per metric, over the reference population.
    pub summaries: Vec<Option<Summary>>,
    pub rows: Vec<Row<'a, T>>,
}

/// Ordering applied to a table before truncation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sort<M> {
    pub metric: M,
    pub descending: bool,
}

impl<T, M: Copy + PartialEq> Table<'_, T, M> {
    /// Sorts by a metric. Rows without a value always sink to the bottom.
    /// Ties keep their previous relative order (stable sort).
    pub fn sort(&mut self, sort: Sort<M>) {
        let Some(index) = self.metrics.iter().position(|m| *m == sort.metric) else {
            return;
        };
        self.rows
            .sort_by(|a, b| match (a.values[index], b.values[index]) {
                (Some(x), Some(y)) => {
                    let ord = x.total_cmp(&y);
                    if sort.descending { ord.reverse() } else { ord }
                }
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            });
    }

    pub fn truncate(&mut self, limit: usize) {
        self.rows.truncate(limit);
    }
}

fn build_table<'a, T, M: Copy>(
    population: &[&'a T],
    displayed: impl Iterator<Item = &'a T>,
    metrics: &[M],
    value: impl Fn(&T, M) -> Option<f64>,
    polarity: impl Fn(M) -> Polarity,
) -> Table<'a, T, M> {
    let reference: Vec<Vec<f64>> = metrics
        .iter()
        .map(|&m| sorted_finite(population.iter().filter_map(|subject| value(subject, m))))
        .collect();
    let rows = displayed
        .map(|subject| {
            let values: Vec<Option<f64>> = metrics.iter().map(|&m| value(subject, m)).collect();
            let percentiles = values
                .iter()
                .zip(metrics)
                .zip(&reference)
                .map(|((v, &m), sorted)| {
                    v.and_then(|v| percentile_of(v, sorted))
                        .map(|p| orient(p, polarity(m)))
                })
                .collect();
            Row {
                subject,
                values,
                percentiles,
            }
        })
        .collect();
    Table {
        metrics: metrics.to_vec(),
        population: population.len(),
        summaries: reference
            .iter()
            .map(|sorted| Summary::from_sorted(sorted))
            .collect(),
        rows,
    }
}

/// Which skaters to compare and which to return.
#[derive(Debug, Clone, PartialEq)]
pub struct SkaterFilter {
    pub situation: Situation,
    pub position: PositionFilter,
    /// Only these teams' skaters are returned. Empty means every team.
    pub teams: Vec<TeamCode>,
    pub min_toi_minutes: f64,
}

impl SkaterFilter {
    fn in_population(&self, record: &SkaterRecord) -> bool {
        record.situation == self.situation
            && self.position.matches(record.player.position)
            && record.stats.toi_seconds / 60.0 >= self.min_toi_minutes
    }

    fn displayed(&self, record: &SkaterRecord) -> bool {
        self.teams.is_empty() || self.teams.contains(&record.player.team)
    }
}

pub fn skater_table<'a>(
    snapshot: &'a SeasonSnapshot,
    filter: &SkaterFilter,
    metrics: &[SkaterMetric],
) -> Table<'a, SkaterRecord, SkaterMetric> {
    let population: Vec<&SkaterRecord> = snapshot
        .skaters
        .iter()
        .filter(|r| filter.in_population(r))
        .collect();
    let displayed = population
        .clone()
        .into_iter()
        .filter(|r| filter.displayed(r));
    build_table(
        &population,
        displayed,
        metrics,
        |r, m| m.compute(&r.stats),
        |m| m.def().polarity,
    )
}

/// A team's stat line paired with its standings, ready for metric computation.
#[derive(Debug, Clone, PartialEq)]
pub struct TeamSubject<'a> {
    pub record: &'a TeamRecord,
    pub season: &'a crate::snapshot::TeamSeason,
}

pub fn team_table<'a>(
    snapshot: &'a SeasonSnapshot,
    situation: Situation,
    metrics: &[TeamMetric],
) -> Table<'a, TeamRecord, TeamMetric> {
    let population: Vec<&TeamRecord> = snapshot.team_stats_in(situation).collect();
    let value = |record: &TeamRecord, metric: TeamMetric| {
        let standings = snapshot
            .team(record.team)
            .and_then(|t| t.standings.as_ref());
        metric.compute(TeamInputs {
            stats: &record.stats,
            standings,
        })
    };
    build_table(
        &population,
        population.clone().into_iter(),
        metrics,
        value,
        |m| m.def().polarity,
    )
}

#[derive(Debug, Clone, PartialEq)]
pub struct CardEntry {
    pub metric: SkaterMetric,
    pub value: Option<f64>,
    /// Oriented so that higher is better.
    pub percentile: Option<f64>,
    /// Median among peers.
    pub peer_median: Option<f64>,
}

/// A JFresh-style percentile card for one skater.
#[derive(Debug, Clone, PartialEq)]
pub struct SkaterCard<'a> {
    pub record: &'a SkaterRecord,
    pub peer_group: PositionGroup,
    /// Number of peers (same position group, meeting the ice-time minimum).
    pub peers: usize,
    /// Whether the skater met the ice-time minimum themself. Percentiles for players
    /// below it are still computed against the qualified peers, but are less reliable.
    pub meets_minimum: bool,
    pub entries: Vec<CardEntry>,
}

pub fn skater_card<'a>(
    snapshot: &'a SeasonSnapshot,
    id: PlayerId,
    situation: Situation,
    metrics: &[SkaterMetric],
    min_toi_minutes: f64,
) -> Option<SkaterCard<'a>> {
    let record = snapshot.skater(id, situation)?;
    let group = record.player.position.group();
    let peers: Vec<&SkaterRecord> = snapshot
        .skaters_in(situation)
        .filter(|r| {
            r.player.position.group() == group && r.stats.toi_seconds / 60.0 >= min_toi_minutes
        })
        .collect();
    let entries = metrics
        .iter()
        .map(|&metric| {
            let sorted = sorted_finite(peers.iter().filter_map(|r| metric.compute(&r.stats)));
            let value = metric.compute(&record.stats);
            CardEntry {
                metric,
                value,
                percentile: value
                    .and_then(|v| percentile_of(v, &sorted))
                    .map(|p| orient(p, metric.def().polarity)),
                peer_median: Summary::from_sorted(&sorted).map(|s| s.median),
            }
        })
        .collect();
    Some(SkaterCard {
        record,
        peer_group: group,
        peers: peers.len(),
        meets_minimum: record.stats.toi_seconds / 60.0 >= min_toi_minutes,
        entries,
    })
}

/// Lower-cases and strips diacritics so "stutzle" finds "Stützle".
pub fn fold(text: &str) -> String {
    deunicode(text).to_lowercase()
}

/// Finds skaters whose name contains every whitespace-separated term of `query`.
/// Names that start with the query rank first, then players with more ice time.
pub fn search_skaters<'a>(
    snapshot: &'a SeasonSnapshot,
    query: &str,
    limit: usize,
) -> Vec<&'a PlayerInfo> {
    let needle = fold(query);
    let terms: Vec<&str> = needle.split_whitespace().collect();
    if terms.is_empty() {
        return Vec::new();
    }
    // Each player appears once per situation; keep their largest-sample record.
    let mut best: std::collections::HashMap<PlayerId, &SkaterRecord> =
        std::collections::HashMap::new();
    for record in &snapshot.skaters {
        best.entry(record.player.id)
            .and_modify(|kept| {
                if record.stats.toi_seconds > kept.stats.toi_seconds {
                    *kept = record;
                }
            })
            .or_insert(record);
    }
    let mut hits: Vec<(bool, f64, &SkaterRecord)> = best
        .into_values()
        .filter_map(|r| {
            let name = fold(&r.player.name);
            terms.iter().all(|t| name.contains(t)).then(|| {
                let starts = name.split(' ').any(|word| word.starts_with(terms[0]));
                (starts, r.stats.toi_seconds, r)
            })
        })
        .collect();
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.total_cmp(&a.1))
            .then(a.2.player.name.cmp(&b.2.player.name))
    });
    hits.into_iter()
        .take(limit)
        .map(|(_, _, r)| &r.player)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::{SNAPSHOT_FORMAT, TeamSeason};
    use crate::{Position, Season, SkaterStats, Standings, TeamInfo, TeamStats};
    use chrono::DateTime;
    use pretty_assertions::assert_eq;

    fn skater(
        id: u32,
        name: &str,
        team: &str,
        position: Position,
        toi_min: f64,
        goals: f64,
    ) -> SkaterRecord {
        SkaterRecord {
            player: PlayerInfo {
                id: PlayerId(id),
                name: name.into(),
                team: TeamCode::parse(team).unwrap(),
                position,
            },
            situation: Situation::FiveOnFive,
            stats: SkaterStats {
                games_played: 10,
                toi_seconds: toi_min * 60.0,
                goals,
                xgf: goals,
                xga: 10.0 - goals,
                ..SkaterStats::default()
            },
        }
    }

    fn snapshot() -> SeasonSnapshot {
        let mut skaters = vec![
            skater(1, "Leon Draisaitl", "EDM", Position::Center, 1000.0, 30.0),
            skater(2, "Tim Stützle", "OTT", Position::Center, 900.0, 20.0),
            skater(3, "Mitch Marner", "TOR", Position::RightWing, 950.0, 15.0),
            skater(4, "Cale Makar", "COL", Position::Defense, 1200.0, 10.0),
            skater(5, "Fringe Forward", "TOR", Position::LeftWing, 50.0, 5.0),
        ];
        let mut all = skaters[0].clone();
        all.situation = Situation::All;
        skaters.push(all);
        let team = |code: &str, gf: f64| TeamRecord {
            team: TeamCode::parse(code).unwrap(),
            situation: Situation::FiveOnFive,
            stats: TeamStats {
                games_played: 82,
                toi_seconds: 3600.0 * 60.0,
                gf,
                ga: 150.0,
                ..TeamStats::default()
            },
        };
        SeasonSnapshot {
            format: SNAPSHOT_FORMAT,
            season: Season::new(2024).unwrap(),
            generated_at: DateTime::from_timestamp(0, 0).unwrap(),
            sources: vec![],
            teams: vec![TeamSeason {
                info: TeamInfo::fallback(TeamCode::parse("EDM").unwrap()),
                standings: Some(Standings {
                    games_played: 82,
                    wins: 48,
                    losses: 29,
                    ot_losses: 5,
                    points: 101,
                }),
            }],
            skaters,
            team_stats: vec![team("EDM", 180.0), team("TOR", 160.0), team("OTT", 140.0)],
        }
    }

    fn filter() -> SkaterFilter {
        SkaterFilter {
            situation: Situation::FiveOnFive,
            position: PositionFilter::Forwards,
            teams: vec![],
            min_toi_minutes: 100.0,
        }
    }

    #[test]
    fn skater_table_applies_population_filters() {
        let snap = snapshot();
        let table = skater_table(&snap, &filter(), &[SkaterMetric::Goals]);
        let ids: Vec<u32> = table.rows.iter().map(|r| r.subject.player.id.0).collect();
        assert_eq!(ids, vec![1, 2, 3]);
        assert_eq!(table.population, 3);
        assert_eq!(table.summaries[0].unwrap().median, 20.0);
    }

    #[test]
    fn team_filter_does_not_change_percentiles() {
        let snap = snapshot();
        let everyone = skater_table(&snap, &filter(), &[SkaterMetric::Goals]);
        let toronto = skater_table(
            &snap,
            &SkaterFilter {
                teams: vec![TeamCode::parse("TOR").unwrap()],
                ..filter()
            },
            &[SkaterMetric::Goals],
        );
        assert_eq!(toronto.rows.len(), 1);
        assert_eq!(toronto.population, everyone.population);
        let marner = everyone
            .rows
            .iter()
            .find(|r| r.subject.player.id.0 == 3)
            .unwrap();
        assert_eq!(toronto.rows[0].percentiles, marner.percentiles);
    }

    #[test]
    fn percentiles_are_oriented_for_lower_is_better_metrics() {
        let snap = snapshot();
        let table = skater_table(&snap, &filter(), &[SkaterMetric::XgaPer60]);
        // Draisaitl allows the fewest expected goals, so he ranks best.
        let best = table
            .rows
            .iter()
            .max_by(|a, b| a.percentiles[0].partial_cmp(&b.percentiles[0]).unwrap())
            .unwrap();
        assert_eq!(best.subject.player.id.0, 1);
    }

    #[test]
    fn sort_places_missing_values_last_and_truncates() {
        let snap = snapshot();
        let mut table = skater_table(
            &snap,
            &SkaterFilter {
                min_toi_minutes: 0.0,
                position: PositionFilter::All,
                ..filter()
            },
            &[SkaterMetric::Goals, SkaterMetric::FaceoffPct],
        );
        table.sort(Sort {
            metric: SkaterMetric::Goals,
            descending: false,
        });
        let goals: Vec<f64> = table.rows.iter().map(|r| r.values[0].unwrap()).collect();
        assert_eq!(goals, vec![5.0, 10.0, 15.0, 20.0, 30.0]);
        table.sort(Sort {
            metric: SkaterMetric::FaceoffPct,
            descending: true,
        });
        assert!(table.rows.iter().all(|r| r.values[1].is_none()));
        table.truncate(2);
        assert_eq!(table.rows.len(), 2);
    }

    #[test]
    fn card_compares_with_position_peers() {
        let snap = snapshot();
        let card = skater_card(
            &snap,
            PlayerId(1),
            Situation::FiveOnFive,
            &[SkaterMetric::Goals],
            100.0,
        )
        .unwrap();
        assert_eq!(card.peer_group, PositionGroup::Forward);
        assert_eq!(card.peers, 3);
        assert!(card.meets_minimum);
        assert_eq!(card.entries[0].value, Some(30.0));
        assert!((card.entries[0].percentile.unwrap() - 100.0 * 2.5 / 3.0).abs() < 1e-9);
        assert_eq!(card.entries[0].peer_median, Some(20.0));

        let fringe = skater_card(
            &snap,
            PlayerId(5),
            Situation::FiveOnFive,
            &[SkaterMetric::Goals],
            100.0,
        )
        .unwrap();
        assert!(!fringe.meets_minimum);
        assert_eq!(fringe.entries[0].percentile, Some(0.0));
        assert!(skater_card(&snap, PlayerId(999), Situation::FiveOnFive, &[], 0.0).is_none());
    }

    #[test]
    fn team_table_uses_standings_when_present() {
        let snap = snapshot();
        let table = team_table(
            &snap,
            Situation::FiveOnFive,
            &[TeamMetric::Points, TeamMetric::GoalsForPer60],
        );
        assert_eq!(table.population, 3);
        let edm = table
            .rows
            .iter()
            .find(|r| r.subject.team.as_str() == "EDM")
            .unwrap();
        assert_eq!(edm.values[0], Some(101.0));
        assert_eq!(edm.values[1], Some(3.0));
        let tor = table
            .rows
            .iter()
            .find(|r| r.subject.team.as_str() == "TOR")
            .unwrap();
        assert_eq!(tor.values[0], None);
    }

    #[test]
    fn search_is_accent_insensitive_and_ranked() {
        let snap = snapshot();
        let names = |q: &str| -> Vec<String> {
            search_skaters(&snap, q, 5)
                .into_iter()
                .map(|p| p.name.clone())
                .collect()
        };
        assert_eq!(names("stutz"), vec!["Tim Stützle"]);
        assert_eq!(names("STÜTZLE tim"), vec!["Tim Stützle"]);
        assert_eq!(names("   "), Vec::<String>::new());
        // Draisaitl has a 5v5 record and an all-situations record but is returned once.
        assert_eq!(names("leon"), vec!["Leon Draisaitl"]);
    }
}
