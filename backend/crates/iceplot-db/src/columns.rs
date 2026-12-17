//! The statistics columns, listed once.
//!
//! Every query and bulk load is generated from these lists, and a test checks them
//! against the live schema, so the code and the tables cannot drift apart.

use iceplot_core::{OffIce, SkaterStats, TeamStats};

use crate::cells::Cell;
use crate::{DbError, Grain};

/// How a column is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A whole number of events: `smallint` per game, `integer` per season.
    Count,
    /// A fractional quantity (seconds, expected goals): `real` per game,
    /// `double precision` per season.
    Amount,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Column {
    pub(crate) name: &'static str,
    pub(crate) kind: Kind,
}

const fn count(name: &'static str) -> Column {
    Column {
        name,
        kind: Kind::Count,
    }
}

const fn amount(name: &'static str) -> Column {
    Column {
        name,
        kind: Kind::Amount,
    }
}

/// Skater counts, in the order of [`skater_values`].
pub(crate) const SKATER: [Column; 27] = [
    amount("toi_seconds"),
    count("goals"),
    count("primary_assists"),
    count("secondary_assists"),
    count("shots_on_goal"),
    count("shot_attempts"),
    amount("ixg"),
    count("hits"),
    count("takeaways"),
    count("giveaways"),
    count("blocks"),
    count("penalties_taken"),
    count("penalties_drawn"),
    count("faceoffs_won"),
    count("faceoffs_lost"),
    count("cf"),
    count("ca"),
    count("sf"),
    count("sa"),
    count("gf"),
    count("ga"),
    amount("xgf"),
    amount("xga"),
    count("hdcf"),
    count("hdca"),
    count("oz_starts"),
    count("dz_starts"),
];

/// Team events while a skater was on the bench. Present for all four or none.
pub(crate) const OFF_ICE: [Column; 4] = [
    count("off_cf"),
    count("off_ca"),
    amount("off_xgf"),
    amount("off_xga"),
];

/// Team counts, in the order of [`team_values`].
pub(crate) const TEAM: [Column; 11] = [
    amount("toi_seconds"),
    count("gf"),
    count("ga"),
    amount("xgf"),
    amount("xga"),
    count("cf"),
    count("ca"),
    count("sf"),
    count("sa"),
    count("hdcf"),
    count("hdca"),
];

pub(crate) fn skater_values(s: &SkaterStats) -> [f64; 27] {
    [
        s.toi_seconds,
        s.goals,
        s.primary_assists,
        s.secondary_assists,
        s.shots_on_goal,
        s.shot_attempts,
        s.ixg,
        s.hits,
        s.takeaways,
        s.giveaways,
        s.blocks,
        s.penalties_taken,
        s.penalties_drawn,
        s.faceoffs_won,
        s.faceoffs_lost,
        s.cf,
        s.ca,
        s.sf,
        s.sa,
        s.gf,
        s.ga,
        s.xgf,
        s.xga,
        s.hdcf,
        s.hdca,
        s.oz_starts,
        s.dz_starts,
    ]
}

pub(crate) fn off_ice_values(off: Option<OffIce>) -> Option<[f64; 4]> {
    off.map(|o| [o.cf, o.ca, o.xgf, o.xga])
}

pub(crate) fn skater_stats(
    games_played: u32,
    v: &[f64; 27],
    off_ice: Option<[f64; 4]>,
) -> SkaterStats {
    SkaterStats {
        games_played,
        toi_seconds: v[0],
        goals: v[1],
        primary_assists: v[2],
        secondary_assists: v[3],
        shots_on_goal: v[4],
        shot_attempts: v[5],
        ixg: v[6],
        hits: v[7],
        takeaways: v[8],
        giveaways: v[9],
        blocks: v[10],
        penalties_taken: v[11],
        penalties_drawn: v[12],
        faceoffs_won: v[13],
        faceoffs_lost: v[14],
        cf: v[15],
        ca: v[16],
        sf: v[17],
        sa: v[18],
        gf: v[19],
        ga: v[20],
        xgf: v[21],
        xga: v[22],
        hdcf: v[23],
        hdca: v[24],
        oz_starts: v[25],
        dz_starts: v[26],
        off_ice: off_ice.map(|o| OffIce {
            cf: o[0],
            ca: o[1],
            xgf: o[2],
            xga: o[3],
        }),
    }
}

pub(crate) fn team_values(s: &TeamStats) -> [f64; 11] {
    [
        s.toi_seconds,
        s.gf,
        s.ga,
        s.xgf,
        s.xga,
        s.cf,
        s.ca,
        s.sf,
        s.sa,
        s.hdcf,
        s.hdca,
    ]
}

pub(crate) fn team_stats(games_played: u32, v: &[f64; 11]) -> TeamStats {
    TeamStats {
        games_played,
        toi_seconds: v[0],
        gf: v[1],
        ga: v[2],
        xgf: v[3],
        xga: v[4],
        cf: v[5],
        ca: v[6],
        sf: v[7],
        sa: v[8],
        hdcf: v[9],
        hdca: v[10],
    }
}

/// Counts arrive as `f64` because the domain model keeps one numeric type; they are
/// stored exactly as integers. Anything fractional or negative is a source error and
/// is rejected rather than rounded.
fn whole(column: &'static str, value: f64, max: f64) -> Result<f64, DbError> {
    let rounded = value.round();
    if value.is_finite() && (value - rounded).abs() < 1e-6 && (0.0..=max).contains(&rounded) {
        Ok(rounded)
    } else {
        Err(DbError::NotACount { column, value })
    }
}

fn finite(column: &'static str, value: f64) -> Result<f64, DbError> {
    if value.is_finite() && value >= 0.0 {
        Ok(value)
    } else {
        Err(DbError::NotAnAmount { column, value })
    }
}

/// Encodes one value for `column` at `grain`, checking it on the way.
#[allow(clippy::cast_possible_truncation)] // Range-checked just above each cast.
pub(crate) fn cell(
    column: Column,
    grain: Grain,
    value: Option<f64>,
) -> Result<Cell<'static>, DbError> {
    Ok(match (column.kind, grain) {
        (Kind::Count, Grain::Game) => Cell::SmallInt(
            value
                .map(|v| whole(column.name, v, f64::from(i16::MAX)).map(|v| v as i16))
                .transpose()?,
        ),
        (Kind::Count, Grain::Season) => Cell::Int(
            value
                .map(|v| whole(column.name, v, f64::from(i32::MAX)).map(|v| v as i32))
                .transpose()?,
        ),
        (Kind::Amount, Grain::Game) => Cell::Real(
            value
                .map(|v| finite(column.name, v).map(|v| v as f32))
                .transpose()?,
        ),
        (Kind::Amount, Grain::Season) => {
            Cell::Double(value.map(|v| finite(column.name, v)).transpose()?)
        }
    })
}

/// `name, name, ...` for a column list.
pub(crate) fn names(columns: &[Column]) -> String {
    columns
        .iter()
        .map(|c| c.name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// What an aggregate over game rows is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    /// Read into the domain model: every value as `float8`.
    Read,
    /// Stored as season totals: counts as `integer`, amounts as `float8`.
    Store,
}

/// `sum(...)` expressions over game rows aliased `g`, one per column.
pub(crate) fn sums(columns: &[Column], usage: Use) -> String {
    columns
        .iter()
        .map(|c| match (c.kind, usage) {
            (Kind::Count, Use::Store) => format!("sum(g.{0})::int4", c.name),
            (Kind::Count, Use::Read) => format!("sum(g.{0})::float8", c.name),
            (Kind::Amount, _) => format!("sum(g.{0}::float8)", c.name),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Off-ice sums, kept only when every game has them: a total over some of a
/// player's games would make their relative metrics wrong.
pub(crate) fn off_ice_sums(usage: Use) -> String {
    OFF_ICE
        .iter()
        .map(|c| {
            let sum = match (c.kind, usage) {
                (Kind::Count, Use::Store) => format!("sum(g.{0})::int4", c.name),
                (Kind::Count, Use::Read) => format!("sum(g.{0})::float8", c.name),
                (Kind::Amount, _) => format!("sum(g.{0}::float8)", c.name),
            };
            format!("CASE WHEN count(g.off_cf) = count(*) THEN {sum} END")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Season columns read as `float8`, for rows aliased `s`.
pub(crate) fn as_float(columns: &[Column]) -> String {
    columns
        .iter()
        .map(|c| format!("s.{}::float8", c.name))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
// Round trips must be exact. `allow`, not `expect`: Clippy releases disagree on
// whether `float_cmp` fires on these assertions.
#[allow(clippy::float_cmp)]
mod tests {
    use super::*;

    #[test]
    fn skater_values_round_trip_field_by_field() {
        // Distinct values everywhere, so a swapped pair of fields cannot pass.
        let mut values = [0.0; 27];
        for (i, v) in values.iter_mut().enumerate() {
            *v = f64::from(u8::try_from(i).unwrap()) + 1.0;
        }
        let stats = skater_stats(41, &values, Some([90.0, 91.0, 92.0, 93.0]));
        assert_eq!(skater_values(&stats), values);
        assert_eq!(
            off_ice_values(stats.off_ice),
            Some([90.0, 91.0, 92.0, 93.0])
        );
        assert_eq!(stats.games_played, 41);
        assert_eq!(stats.toi_seconds, 1.0);
        assert_eq!(stats.dz_starts, 27.0);
        assert!(skater_stats(1, &values, None).off_ice.is_none());
    }

    #[test]
    fn team_values_round_trip_field_by_field() {
        let mut values = [0.0; 11];
        for (i, v) in values.iter_mut().enumerate() {
            *v = f64::from(u8::try_from(i).unwrap()) * 2.0 + 1.0;
        }
        assert_eq!(team_values(&team_stats(82, &values)), values);
    }

    #[test]
    fn column_names_are_unique_and_match_their_kind() {
        let mut all: Vec<&str> = SKATER.iter().chain(&OFF_ICE).map(|c| c.name).collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), SKATER.len() + OFF_ICE.len());
        for column in SKATER.iter().chain(&OFF_ICE).chain(&TEAM) {
            let fractional = column.name.contains("xg") || column.name == "toi_seconds";
            assert_eq!(column.kind == Kind::Amount, fractional, "{}", column.name);
        }
    }

    #[test]
    fn aggregates_keep_counts_whole_when_stored() {
        let columns = [count("goals"), amount("xgf")];
        assert_eq!(
            sums(&columns, Use::Store),
            "sum(g.goals)::int4, sum(g.xgf::float8)"
        );
        assert_eq!(
            sums(&columns, Use::Read),
            "sum(g.goals)::float8, sum(g.xgf::float8)"
        );
        assert!(off_ice_sums(Use::Read).starts_with("CASE WHEN count(g.off_cf) = count(*)"));
        assert_eq!(as_float(&columns), "s.goals::float8, s.xgf::float8");
        assert_eq!(names(&columns), "goals, xgf");
    }

    #[test]
    fn counts_must_be_whole_and_in_range() {
        let goals = count("goals");
        assert_eq!(
            cell(goals, Grain::Game, Some(3.0)).unwrap(),
            Cell::SmallInt(Some(3))
        );
        assert_eq!(
            cell(goals, Grain::Season, Some(52.000_000_1)).unwrap(),
            Cell::Int(Some(52))
        );
        assert_eq!(
            cell(goals, Grain::Game, None).unwrap(),
            Cell::SmallInt(None)
        );
        for bad in [2.5, -1.0, f64::NAN, 40_000.0] {
            assert!(
                matches!(
                    cell(goals, Grain::Game, Some(bad)),
                    Err(DbError::NotACount {
                        column: "goals",
                        ..
                    })
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn amounts_must_be_finite_and_non_negative() {
        let xgf = amount("xgf");
        assert_eq!(
            cell(xgf, Grain::Game, Some(1.25)).unwrap(),
            Cell::Real(Some(1.25))
        );
        assert_eq!(
            cell(xgf, Grain::Season, Some(80.5)).unwrap(),
            Cell::Double(Some(80.5))
        );
        for bad in [-0.1, f64::INFINITY, f64::NAN] {
            assert!(cell(xgf, Grain::Season, Some(bad)).is_err(), "{bad}");
        }
    }

    /// Every statistics table has exactly the columns the catalogue names, with the
    /// storage type each grain needs.
    #[tokio::test]
    async fn catalogue_matches_the_schema() {
        let test = crate::testing::TestDb::new().await;
        let client = test.client().await;
        let expect = |columns: &[Column], grain: Grain| -> Vec<(String, String)> {
            columns
                .iter()
                .map(|c| {
                    let ty = match (c.kind, grain) {
                        (Kind::Count, Grain::Game) => "smallint",
                        (Kind::Count, Grain::Season) => "integer",
                        (Kind::Amount, Grain::Game) => "real",
                        (Kind::Amount, Grain::Season) => "double precision",
                    };
                    (c.name.to_owned(), ty.to_owned())
                })
                .collect()
        };
        let tables = [
            (
                "skater_game_stats",
                [&SKATER[..], &OFF_ICE[..]].concat(),
                Grain::Game,
            ),
            (
                "skater_season_stats",
                [&SKATER[..], &OFF_ICE[..]].concat(),
                Grain::Season,
            ),
            ("team_game_stats", TEAM.to_vec(), Grain::Game),
            ("team_season_stats", TEAM.to_vec(), Grain::Season),
        ];
        for (table, columns, grain) in tables {
            let names: Vec<&str> = columns.iter().map(|c| c.name).collect();
            // Domains resolve to their base type, so a count reads as smallint.
            let actual: Vec<(String, String)> = client
                .query(
                    "SELECT a.attname::text,
                            format_type(coalesce(nullif(t.typbasetype, 0), t.oid), NULL)
                     FROM pg_attribute a JOIN pg_type t ON t.oid = a.atttypid
                     WHERE a.attrelid = $1::text::regclass AND a.attnum > 0
                       AND NOT a.attisdropped AND a.attname = ANY($2::text[])
                     ORDER BY a.attnum",
                    &[&table, &names],
                )
                .await
                .expect("columns")
                .iter()
                .map(|row| (row.get(0), row.get(1)))
                .collect();
            assert_eq!(actual, expect(&columns, grain), "{table}");
        }
    }
}
