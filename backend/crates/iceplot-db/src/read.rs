//! Reading statistics back as domain snapshots.

use chrono::{DateTime, NaiveDate, Utc};
use iceplot_core::snapshot::{SNAPSHOT_FORMAT, TeamSeason};
use iceplot_core::{
    DateRange, GameType, PlayerId, PlayerInfo, Season, SeasonSnapshot, Situation, SkaterRecord,
    SourceAttribution, Standings, TeamCode, TeamInfo, TeamRecord,
};
use tokio_postgres::Row;
use tokio_postgres::types::ToSql;

use crate::columns::{self, OFF_ICE, SKATER, TEAM, Use};
use crate::{Coverage, DataVersion, Db, DbError, Grain, SnapshotKey, Source};

impl Db {
    /// The current data version: the newest successful ingest run.
    pub async fn version(&self) -> Result<DataVersion, DbError> {
        let row = self
            .pool
            .get()
            .await?
            .query_one(
                "SELECT coalesce(max(id), 0), max(finished_at)
                 FROM ingest_runs WHERE status = 'succeeded'",
                &[],
            )
            .await?;
        Ok(DataVersion {
            run: row.get(0),
            updated_at: row.get(1),
        })
    }

    /// Every known source, best first.
    pub async fn sources(&self) -> Result<Vec<Source>, DbError> {
        let rows = self
            .pool
            .get()
            .await?
            .query("SELECT id, name, url, rank FROM sources ORDER BY rank", &[])
            .await?;
        Ok(rows
            .iter()
            .map(|r| Source {
                id: r.get(0),
                name: r.get(1),
                url: r.get(2),
                rank: r.get(3),
            })
            .collect())
    }

    /// What has been loaded: newest season first, then best source first.
    pub async fn coverage(&self) -> Result<Vec<Coverage>, DbError> {
        let rows = self
            .pool
            .get()
            .await?
            .query(
                "SELECT c.source_id, c.season::int2, c.game_type::text, c.grain, c.situations,
                        c.skater_rows::int4, c.team_rows::int4, c.first_game_date,
                        c.last_game_date, c.updated_at
                 FROM coverage c JOIN sources s ON s.id = c.source_id
                 ORDER BY c.season DESC, c.game_type, s.rank",
                &[],
            )
            .await?;
        rows.iter().map(coverage).collect()
    }

    /// The statistics for `key`, or `None` when that source has nothing for the season.
    pub async fn snapshot(&self, key: &SnapshotKey) -> Result<Option<SeasonSnapshot>, DbError> {
        let client = self.pool.get().await?;
        let year = year(key.season);
        let found = client
            .query_opt(
                "SELECT grain, updated_at FROM coverage
                 WHERE source_id = $1::text AND season = $2::int2 AND game_type = $3::text",
                &[&key.source, &year, &key.game_type.id()],
            )
            .await?;
        let Some(found) = found else {
            return Ok(None);
        };
        let grain = grain(found.get(0))?;
        let updated_at: DateTime<Utc> = found.get(1);
        if key.dates.is_some() && grain == Grain::Season {
            return Err(DbError::NoGameLogs {
                source_name: key.source.clone(),
                season: format!("{} {}", key.season, key.game_type.label()),
            });
        }

        let (from, to) = key
            .dates
            .map_or((None, None), |d| (Some(d.from()), Some(d.to())));
        let scope: [&(dyn ToSql + Sync); 3] = [&key.source, &year, &key.game_type.id()];
        let ranged: [&(dyn ToSql + Sync); 5] =
            [&key.source, &year, &key.game_type.id(), &from, &to];
        let (skater_sql, team_sql) = if key.dates.is_some() {
            (skaters_in_range(), teams_in_range())
        } else {
            (skaters_for_season(), teams_for_season())
        };
        let params: &[&(dyn ToSql + Sync)] = if key.dates.is_some() { &ranged } else { &scope };

        // One connection, several queries in flight at once.
        let season_only: [&(dyn ToSql + Sync); 1] = [&year];
        let source_and_season: [&(dyn ToSql + Sync); 2] = [&key.source, &year];
        let (teams, skaters, team_stats, attributions) = tokio::try_join!(
            client.query(
                "SELECT team::text, name, conference, division, source_id,
                        games_played::int4, wins::int4, losses::int4, ot_losses::int4,
                        points::int4
                 FROM team_seasons WHERE season = $1::int2 ORDER BY team",
                &season_only,
            ),
            client.query(&skater_sql, params),
            client.query(&team_sql, params),
            client.query(
                "SELECT name, url FROM sources
                 WHERE id = $1::text
                    OR id IN (SELECT source_id FROM team_seasons
                              WHERE season = $2::int2 AND source_id IS NOT NULL)
                 ORDER BY id <> $1::text, rank",
                &source_and_season,
            ),
        )?;

        Ok(Some(SeasonSnapshot {
            format: SNAPSHOT_FORMAT,
            season: key.season,
            generated_at: updated_at,
            sources: attributions
                .iter()
                .map(|r| SourceAttribution {
                    name: r.get(0),
                    url: r.get(1),
                })
                .collect(),
            teams: teams.iter().map(team_season).collect::<Result<_, _>>()?,
            skaters: skaters
                .iter()
                .map(skater_record)
                .collect::<Result<_, _>>()?,
            team_stats: team_stats
                .iter()
                .map(team_record)
                .collect::<Result<_, _>>()?,
        }))
    }
}

/// Leading columns shared by every skater query, before the statistics.
const SKATER_KEYS: usize = 6;
/// Leading columns shared by every team query, before the statistics.
const TEAM_KEYS: usize = 3;

fn skaters_for_season() -> String {
    format!(
        "SELECT s.player_id, p.name, s.team::text, s.position::text, s.situation::text,
                s.games_played::int4, {stats}, {off}
         FROM skater_season_stats s JOIN players p ON p.id = s.player_id
         WHERE s.source_id = $1::text AND s.season = $2::int2 AND s.game_type = $3::text
         ORDER BY s.situation, s.player_id",
        stats = columns::as_float(&SKATER),
        off = columns::as_float(&OFF_ICE),
    )
}

/// The same shape as [`skaters_for_season`], summed over games between two dates. A
/// player traded mid-span is listed with the team and position of their last game.
fn skaters_in_range() -> String {
    let latest = "ORDER BY g.game_date DESC, g.game_id DESC";
    format!(
        "SELECT g.player_id, p.name, (array_agg(g.team::text {latest}))[1],
                (array_agg(g.position::text {latest}))[1], g.situation::text,
                count(*)::int4, {sums}, {off}
         FROM skater_game_stats g JOIN players p ON p.id = g.player_id
         WHERE g.source_id = $1::text AND g.season = $2::int2 AND g.game_type = $3::text
           AND g.game_date BETWEEN $4::date AND $5::date
         GROUP BY g.situation, g.player_id, p.name
         ORDER BY g.situation, g.player_id",
        sums = columns::sums(&SKATER, Use::Read),
        off = columns::off_ice_sums(Use::Read),
    )
}

fn teams_for_season() -> String {
    format!(
        "SELECT s.team::text, s.situation::text, s.games_played::int4, {stats}
         FROM team_season_stats s
         WHERE s.source_id = $1::text AND s.season = $2::int2 AND s.game_type = $3::text
         ORDER BY s.situation, s.team",
        stats = columns::as_float(&TEAM),
    )
}

fn teams_in_range() -> String {
    format!(
        "SELECT g.team::text, g.situation::text, count(*)::int4, {sums}
         FROM team_game_stats g
         WHERE g.source_id = $1::text AND g.season = $2::int2 AND g.game_type = $3::text
           AND g.game_date BETWEEN $4::date AND $5::date
         GROUP BY g.situation, g.team
         ORDER BY g.situation, g.team",
        sums = columns::sums(&TEAM, Use::Read),
    )
}

fn skater_record(row: &Row) -> Result<SkaterRecord, DbError> {
    let id: i32 = row.try_get(0)?;
    let mut values = [0.0; 27];
    for (i, v) in values.iter_mut().enumerate() {
        *v = row.try_get(SKATER_KEYS + i)?;
    }
    let mut off = [None; 4];
    for (i, v) in off.iter_mut().enumerate() {
        *v = row.try_get::<_, Option<f64>>(SKATER_KEYS + SKATER.len() + i)?;
    }
    let off_ice = match off {
        [Some(a), Some(b), Some(c), Some(d)] => Some([a, b, c, d]),
        _ => None,
    };
    Ok(SkaterRecord {
        player: PlayerInfo {
            id: PlayerId(u32::try_from(id).map_err(|_| DbError::Corrupt(format!("player {id}")))?),
            name: row.try_get(1)?,
            team: TeamCode::parse(row.try_get(2)?)?,
            position: row.try_get::<_, &str>(3)?.parse()?,
        },
        situation: row.try_get::<_, &str>(4)?.parse()?,
        stats: columns::skater_stats(count(row.try_get(5)?)?, &values, off_ice),
    })
}

fn team_record(row: &Row) -> Result<TeamRecord, DbError> {
    let mut values = [0.0; 11];
    for (i, v) in values.iter_mut().enumerate() {
        *v = row.try_get(TEAM_KEYS + i)?;
    }
    Ok(TeamRecord {
        team: TeamCode::parse(row.try_get(0)?)?,
        situation: row.try_get::<_, &str>(1)?.parse()?,
        stats: columns::team_stats(count(row.try_get(2)?)?, &values),
    })
}

fn team_season(row: &Row) -> Result<TeamSeason, DbError> {
    let standings = match (
        row.try_get::<_, Option<i32>>(5)?,
        row.try_get::<_, Option<i32>>(6)?,
        row.try_get::<_, Option<i32>>(7)?,
        row.try_get::<_, Option<i32>>(8)?,
        row.try_get::<_, Option<i32>>(9)?,
    ) {
        (Some(gp), Some(w), Some(l), Some(otl), Some(pts)) => Some(Standings {
            games_played: count(gp)?,
            wins: count(w)?,
            losses: count(l)?,
            ot_losses: count(otl)?,
            points: count(pts)?,
        }),
        _ => None,
    };
    Ok(TeamSeason {
        info: TeamInfo {
            code: TeamCode::parse(row.try_get(0)?)?,
            name: row.try_get(1)?,
            conference: row.try_get(2)?,
            division: row.try_get(3)?,
        },
        standings,
    })
}

fn coverage(row: &Row) -> Result<Coverage, DbError> {
    let first: Option<NaiveDate> = row.try_get(7)?;
    let last: Option<NaiveDate> = row.try_get(8)?;
    let mut situations: Vec<Situation> = row
        .try_get::<_, Vec<String>>(4)?
        .iter()
        .map(|s| s.parse())
        .collect::<Result<_, _>>()?;
    situations.sort_by_key(|s| Situation::ALL.iter().position(|x| x == s));
    Ok(Coverage {
        source: row.try_get(0)?,
        season: Season::new(
            u16::try_from(row.try_get::<_, i16>(1)?)
                .map_err(|_| DbError::Corrupt("negative season".into()))?,
        )?,
        game_type: row.try_get::<_, &str>(2)?.parse::<GameType>()?,
        grain: grain(row.try_get(3)?)?,
        situations,
        skater_rows: count(row.try_get(5)?)?,
        team_rows: count(row.try_get(6)?)?,
        games: match (first, last) {
            (Some(first), Some(last)) => Some(DateRange::new(first, last)?),
            _ => None,
        },
        updated_at: row.try_get(9)?,
    })
}

fn grain(raw: &str) -> Result<Grain, DbError> {
    match raw {
        "game" => Ok(Grain::Game),
        "season" => Ok(Grain::Season),
        other => Err(DbError::Corrupt(format!("grain {other}"))),
    }
}

fn count(value: i32) -> Result<u32, DbError> {
    u32::try_from(value).map_err(|_| DbError::Corrupt(format!("negative count {value}")))
}

#[allow(clippy::cast_possible_wrap)] // Seasons are at most 2100.
const fn year(season: Season) -> i16 {
    season.start_year() as i16
}
