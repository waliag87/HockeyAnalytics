//! Loading statistics.
//!
//! Each load is one ingest run and one transaction: the rows it replaces disappear
//! and the new ones appear together, so readers never see half a season. A failed
//! load leaves the previous data in place and its run marked `failed`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::NaiveDate;
use deadpool_postgres::Transaction;
use futures_util::pin_mut;
use iceplot_core::snapshot::TeamSeason;
use iceplot_core::{
    GameType, PlayerInfo, Season, SeasonSnapshot, Situation, SkaterStats, TeamCode, TeamInfo,
    TeamStats,
};
use tokio_postgres::binary_copy::BinaryCopyInWriter;
use tokio_postgres::types::ToSql;

use crate::cells::Cell;
use crate::columns::{self, Column, OFF_ICE, SKATER, TEAM, Use};
use crate::{Db, DbError, Grain};

/// What a load wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteReport {
    pub run: i64,
    pub games: usize,
    pub skater_rows: usize,
    pub team_rows: usize,
}

/// How a game was decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Regulation,
    Overtime,
    Shootout,
}

impl Decision {
    const fn id(self) -> &'static str {
        match self {
            Self::Regulation => "regulation",
            Self::Overtime => "overtime",
            Self::Shootout => "shootout",
        }
    }
}

/// One game, identified by the NHL's game id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub id: u32,
    pub date: NaiveDate,
    pub home: TeamCode,
    pub away: TeamCode,
    /// Home and away goals, once the game is final.
    pub score: Option<(u16, u16)>,
    pub decided_in: Option<Decision>,
}

/// One skater's counts in one game and situation. `stats.games_played` is ignored.
#[derive(Debug, Clone, PartialEq)]
pub struct SkaterGame {
    pub game_id: u32,
    pub situation: Situation,
    /// The skater, with the team and position they played that game.
    pub player: PlayerInfo,
    pub stats: SkaterStats,
}

/// One team's counts in one game and situation. `stats.games_played` is ignored.
#[derive(Debug, Clone, PartialEq)]
pub struct TeamGame {
    pub game_id: u32,
    pub situation: Situation,
    pub team: TeamCode,
    pub stats: TeamStats,
}

/// Game logs from one source for some games of one season: a day's games, or a
/// whole season's backfill. Loading replaces those games' rows for the source and
/// re-derives the source's season totals from every game it has.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GameLogs {
    pub season: Option<Season>,
    pub game_type: GameType,
    /// Team names, alignment and standings, when the source has them.
    pub teams: Vec<TeamSeason>,
    pub games: Vec<Game>,
    pub skaters: Vec<SkaterGame>,
    pub team_games: Vec<TeamGame>,
}

impl Db {
    /// Replaces `source`'s season totals for the snapshot's season with its rows.
    ///
    /// Refused when the source already has game logs for that season: its season
    /// totals are derived from them, and mixing the two would double count.
    pub async fn write_season(
        &self,
        source: &str,
        game_type: GameType,
        snapshot: &SeasonSnapshot,
    ) -> Result<WriteReport, DbError> {
        if snapshot.skaters.is_empty() {
            return Err(DbError::Invalid(format!(
                "the {} snapshot has no skaters",
                snapshot.season
            )));
        }
        let scope = format!("{} {}, season totals", snapshot.season, game_type.label());
        let run = self.start_run(source, &scope).await?;
        let result = self
            .write_season_rows(run, source, game_type, snapshot)
            .await;
        self.settle(run, result).await
    }

    /// Loads game logs and re-derives the source's season totals from them.
    pub async fn write_games(&self, source: &str, logs: &GameLogs) -> Result<WriteReport, DbError> {
        let season = validate(logs)?;
        let scope = format!(
            "{} {}, {} games",
            season,
            logs.game_type.label(),
            logs.games.len()
        );
        let run = self.start_run(source, &scope).await?;
        let result = self.write_game_rows(run, source, season, logs).await;
        self.settle(run, result).await
    }

    async fn start_run(&self, source: &str, scope: &str) -> Result<i64, DbError> {
        let client = self.pool.get().await?;
        let known = client
            .query_opt("SELECT 1 FROM sources WHERE id = $1::text", &[&source])
            .await?;
        if known.is_none() {
            return Err(DbError::UnknownSource(source.to_owned()));
        }
        let row = client
            .query_one(
                "INSERT INTO ingest_runs (source_id, scope) VALUES ($1::text, $2::text) RETURNING id",
                &[&source, &scope],
            )
            .await?;
        Ok(row.get(0))
    }

    /// Records a failed run; the data it would have replaced is untouched.
    async fn settle(
        &self,
        run: i64,
        result: Result<WriteReport, DbError>,
    ) -> Result<WriteReport, DbError> {
        if let Err(error) = &result {
            let message = error.to_string();
            let marked = async {
                self.pool
                    .get()
                    .await?
                    .execute(
                        "UPDATE ingest_runs SET status = 'failed', finished_at = now(), error = $2::text
                         WHERE id = $1::int8 AND status = 'running'",
                        &[&run, &message],
                    )
                    .await?;
                Ok::<_, DbError>(())
            };
            if let Err(mark_error) = marked.await {
                tracing::error!(run, %mark_error, "could not record a failed ingest run");
            }
        }
        result
    }

    async fn write_season_rows(
        &self,
        run: i64,
        source: &str,
        game_type: GameType,
        snapshot: &SeasonSnapshot,
    ) -> Result<WriteReport, DbError> {
        let season = snapshot.season;
        let mut client = self.pool.get().await?;
        let tx = client.transaction().await?;
        let existing = tx
            .query_opt(
                "SELECT grain FROM coverage
                 WHERE source_id = $1::text AND season = $2::int2 AND game_type = $3::text",
                &[&source, &year(season), &game_type.id()],
            )
            .await?;
        if existing.is_some_and(|row| row.get::<_, &str>(0) == Grain::Game.id()) {
            return Err(DbError::Invalid(format!(
                "{source} has game logs for the {season} {}; its season totals come from them",
                game_type.label()
            )));
        }

        let team_source = team_source(&tx, source, snapshot).await?;
        let referenced = snapshot
            .skaters
            .iter()
            .map(|r| r.player.team)
            .chain(snapshot.team_stats.iter().map(|r| r.team));
        upsert_teams(
            &tx,
            season,
            &snapshot.teams,
            team_source.as_deref(),
            referenced,
        )
        .await?;
        upsert_players(&tx, season, snapshot.skaters.iter().map(|r| &r.player)).await?;

        for table in ["skater_season_stats", "team_season_stats"] {
            tx.execute(
                &format!(
                    "DELETE FROM {table}
                     WHERE source_id = $1::text AND season = $2::int2 AND game_type = $3::text"
                ),
                &[&source, &year(season), &game_type.id()],
            )
            .await?;
        }

        let key = [
            Cell::Text(source),
            Cell::SmallInt(Some(year(season))),
            Cell::Text(game_type.id()),
        ];
        let skater_rows = season_skater_rows(&key, run, snapshot)?;
        copy(
            &tx,
            "skater_season_stats",
            &format!(
                "source_id, season, game_type, situation, player_id, team, position, origin, \
                 ingest_run_id, games_played, {}, {}",
                columns::names(&SKATER),
                columns::names(&OFF_ICE)
            ),
            &skater_rows,
        )
        .await?;
        let team_rows = season_team_rows(&key, run, snapshot)?;
        copy(
            &tx,
            "team_season_stats",
            &format!(
                "source_id, season, game_type, situation, team, origin, ingest_run_id, \
                 games_played, {}",
                columns::names(&TEAM)
            ),
            &team_rows,
        )
        .await?;

        let report = WriteReport {
            run,
            games: 0,
            skater_rows: skater_rows.len(),
            team_rows: team_rows.len(),
        };
        finish(&tx, source, season, game_type, Grain::Season, report).await?;
        tx.commit().await?;
        Ok(report)
    }

    async fn write_game_rows(
        &self,
        run: i64,
        source: &str,
        season: Season,
        logs: &GameLogs,
    ) -> Result<WriteReport, DbError> {
        let game_type = logs.game_type;
        let mut client = self.pool.get().await?;
        let tx = client.transaction().await?;

        let referenced = logs
            .games
            .iter()
            .flat_map(|g| [g.home, g.away])
            .chain(logs.skaters.iter().map(|r| r.player.team))
            .chain(logs.team_games.iter().map(|r| r.team));
        let team_source = (!logs.teams.is_empty()).then_some(source);
        upsert_teams(&tx, season, &logs.teams, team_source, referenced).await?;
        upsert_games(&tx, season, game_type, &logs.games).await?;
        upsert_players(&tx, season, logs.skaters.iter().map(|r| &r.player)).await?;

        let ids: Vec<i32> = logs
            .games
            .iter()
            .map(|g| game_id(g.id))
            .collect::<Result<_, _>>()?;
        for table in ["skater_game_stats", "team_game_stats"] {
            tx.execute(
                &format!(
                    "DELETE FROM {table} WHERE source_id = $1::text AND game_id = ANY($2::int4[])"
                ),
                &[&source, &ids],
            )
            .await?;
        }

        let keys = GameKeys::new(source, season, game_type, &logs.games);
        let skater_rows = game_skater_rows(&keys, run, &logs.skaters)?;
        copy(
            &tx,
            "skater_game_stats",
            &format!(
                "source_id, game_id, season, game_type, game_date, situation, player_id, team, \
                 position, ingest_run_id, {}, {}",
                columns::names(&SKATER),
                columns::names(&OFF_ICE)
            ),
            &skater_rows,
        )
        .await?;
        let team_rows = game_team_rows(&keys, run, &logs.team_games)?;
        copy(
            &tx,
            "team_game_stats",
            &format!(
                "source_id, game_id, season, game_type, game_date, situation, team, \
                 ingest_run_id, {}",
                columns::names(&TEAM)
            ),
            &team_rows,
        )
        .await?;

        roll_up(&tx, run, source, season, game_type).await?;
        let report = WriteReport {
            run,
            games: logs.games.len(),
            skater_rows: skater_rows.len(),
            team_rows: team_rows.len(),
        };
        finish(&tx, source, season, game_type, Grain::Game, report).await?;
        tx.commit().await?;
        Ok(report)
    }
}

/// Checks a batch of game logs against the data model before anything is written.
fn validate(logs: &GameLogs) -> Result<Season, DbError> {
    fn invalid<T>(message: String) -> Result<T, DbError> {
        Err(DbError::Invalid(message))
    }
    let Some(season) = logs.season else {
        return invalid("game logs must name their season".into());
    };
    if logs.games.is_empty() {
        return invalid("game logs must include at least one game".into());
    }
    let mut games: HashMap<u32, &Game> = HashMap::new();
    for game in &logs.games {
        if game.home == game.away {
            return invalid(format!(
                "game {} has {} at home and away",
                game.id, game.home
            ));
        }
        if games.insert(game.id, game).is_some() {
            return invalid(format!("game {} is listed twice", game.id));
        }
    }
    let in_game = |id: u32, team: TeamCode, what: &str| match games.get(&id) {
        None => invalid(format!(
            "{what} refers to game {id}, which is not in the batch"
        )),
        Some(g) if g.home != team && g.away != team => invalid(format!(
            "{what} is for {team}, which did not play in game {id}"
        )),
        Some(_) => Ok(()),
    };
    let mut seen = BTreeSet::new();
    for r in &logs.skaters {
        in_game(
            r.game_id,
            r.player.team,
            &format!("a line for player {}", r.player.id),
        )?;
        if !seen.insert((r.game_id, r.situation, r.player.id)) {
            return invalid(format!(
                "player {} has two {} lines in game {}",
                r.player.id, r.situation, r.game_id
            ));
        }
    }
    let mut seen = BTreeSet::new();
    for r in &logs.team_games {
        in_game(r.game_id, r.team, "a team line")?;
        if !seen.insert((r.game_id, r.situation, r.team)) {
            return invalid(format!(
                "{} has two {} lines in game {}",
                r.team, r.situation, r.game_id
            ));
        }
    }
    Ok(season)
}

/// The source of a snapshot's team names and standings, when it lists one besides
/// the statistics source (the NHL, usually).
async fn team_source(
    tx: &Transaction<'_>,
    source: &str,
    snapshot: &SeasonSnapshot,
) -> Result<Option<String>, DbError> {
    let urls: Vec<&str> = snapshot.sources.iter().map(|s| s.url.as_str()).collect();
    let row = tx
        .query_opt(
            "SELECT id FROM sources WHERE url = ANY($1::text[]) AND id <> $2::text ORDER BY rank LIMIT 1",
            &[&urls, &source],
        )
        .await?;
    Ok(row.map(|r| r.get::<_, String>(0)))
}

/// The leading key cells of a game-grain row, by game id.
struct GameKeys<'a> {
    source: &'a str,
    season: i16,
    game_type: GameType,
    dates: HashMap<u32, NaiveDate>,
}

impl<'a> GameKeys<'a> {
    fn new(source: &'a str, season: Season, game_type: GameType, games: &[Game]) -> Self {
        Self {
            source,
            season: year(season),
            game_type,
            dates: games.iter().map(|g| (g.id, g.date)).collect(),
        }
    }

    fn row(&self, game: u32) -> Result<Vec<Cell<'a>>, DbError> {
        let date = self
            .dates
            .get(&game)
            .ok_or_else(|| DbError::Invalid(format!("game {game} is not in this batch")))?;
        Ok(vec![
            Cell::Text(self.source),
            Cell::Int(Some(game_id(game)?)),
            Cell::SmallInt(Some(self.season)),
            Cell::Text(self.game_type.id()),
            Cell::Date(*date),
        ])
    }
}

fn game_skater_rows<'a>(
    keys: &GameKeys<'a>,
    run: i64,
    lines: &'a [SkaterGame],
) -> Result<Vec<Vec<Cell<'a>>>, DbError> {
    lines
        .iter()
        .map(|r| {
            let mut row = keys.row(r.game_id)?;
            row.extend([
                Cell::Text(r.situation.id()),
                Cell::Int(Some(player_id(&r.player)?)),
                Cell::Text(r.player.team.as_str()),
                Cell::Text(r.player.position.code()),
                Cell::BigInt(run),
            ]);
            stat_cells(
                &mut row,
                &SKATER,
                &columns::skater_values(&r.stats),
                Grain::Game,
            )?;
            off_ice_cells(&mut row, &r.stats, Grain::Game)?;
            Ok(row)
        })
        .collect()
}

fn game_team_rows<'a>(
    keys: &GameKeys<'a>,
    run: i64,
    lines: &'a [TeamGame],
) -> Result<Vec<Vec<Cell<'a>>>, DbError> {
    lines
        .iter()
        .map(|r| {
            let mut row = keys.row(r.game_id)?;
            row.extend([
                Cell::Text(r.situation.id()),
                Cell::Text(r.team.as_str()),
                Cell::BigInt(run),
            ]);
            stat_cells(
                &mut row,
                &TEAM,
                &columns::team_values(&r.stats),
                Grain::Game,
            )?;
            Ok(row)
        })
        .collect()
}

/// One `skater_season_stats` row per snapshot line, after the `key` cells.
fn season_skater_rows<'a>(
    key: &[Cell<'a>],
    run: i64,
    snapshot: &'a SeasonSnapshot,
) -> Result<Vec<Vec<Cell<'a>>>, DbError> {
    snapshot
        .skaters
        .iter()
        .map(|r| {
            let mut row = key.to_vec();
            row.extend([
                Cell::Text(r.situation.id()),
                Cell::Int(Some(player_id(&r.player)?)),
                Cell::Text(r.player.team.as_str()),
                Cell::Text(r.player.position.code()),
                Cell::Text("reported"),
                Cell::BigInt(run),
                Cell::SmallInt(Some(games(r.stats.games_played)?)),
            ]);
            stat_cells(
                &mut row,
                &SKATER,
                &columns::skater_values(&r.stats),
                Grain::Season,
            )?;
            off_ice_cells(&mut row, &r.stats, Grain::Season)?;
            Ok(row)
        })
        .collect()
}

/// One `team_season_stats` row per snapshot line, after the `key` cells.
fn season_team_rows<'a>(
    key: &[Cell<'a>],
    run: i64,
    snapshot: &'a SeasonSnapshot,
) -> Result<Vec<Vec<Cell<'a>>>, DbError> {
    snapshot
        .team_stats
        .iter()
        .map(|r| {
            let mut row = key.to_vec();
            row.extend([
                Cell::Text(r.situation.id()),
                Cell::Text(r.team.as_str()),
                Cell::Text("reported"),
                Cell::BigInt(run),
                Cell::SmallInt(Some(games(r.stats.games_played)?)),
            ]);
            stat_cells(
                &mut row,
                &TEAM,
                &columns::team_values(&r.stats),
                Grain::Season,
            )?;
            Ok(row)
        })
        .collect()
}

/// A team season as written: its identity, the source that vouches for it (none for
/// a directory fallback) and its standings, if known.
struct TeamRow<'a> {
    info: &'a TeamInfo,
    source: Option<&'a str>,
    standings: Option<[i16; 5]>,
}

/// Upserts team seasons. Rows from a named source replace whatever is there; rows
/// from the built-in directory only fill gaps. Standings are never erased by a load
/// that lacks them.
async fn upsert_teams(
    tx: &Transaction<'_>,
    season: Season,
    teams: &[TeamSeason],
    source: Option<&str>,
    referenced: impl Iterator<Item = TeamCode>,
) -> Result<(), DbError> {
    let mut rows: BTreeMap<TeamCode, TeamRow<'_>> = BTreeMap::new();
    for t in teams {
        let standings = t
            .standings
            .map(|s| {
                let small = |v: u32| {
                    i16::try_from(v).map_err(|_| DbError::Invalid(format!("standings value {v}")))
                };
                Ok::<_, DbError>([
                    small(s.games_played)?,
                    small(s.wins)?,
                    small(s.losses)?,
                    small(s.ot_losses)?,
                    small(s.points)?,
                ])
            })
            .transpose()?;
        rows.insert(
            t.info.code,
            TeamRow {
                info: &t.info,
                source,
                standings,
            },
        );
    }
    let fallbacks: Vec<TeamInfo> = referenced
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|code| !rows.contains_key(code))
        .map(TeamInfo::fallback)
        .collect();
    for info in &fallbacks {
        rows.insert(
            info.code,
            TeamRow {
                info,
                source: None,
                standings: None,
            },
        );
    }

    let codes: Vec<&str> = rows.keys().map(TeamCode::as_str).collect();
    let names: Vec<&str> = rows.values().map(|r| r.info.name.as_str()).collect();
    let conferences: Vec<Option<&str>> = rows
        .values()
        .map(|r| r.info.conference.as_deref())
        .collect();
    let divisions: Vec<Option<&str>> = rows.values().map(|r| r.info.division.as_deref()).collect();
    let sources: Vec<Option<&str>> = rows.values().map(|r| r.source).collect();
    let mut standings: [Vec<Option<i16>>; 5] = Default::default();
    for (i, list) in standings.iter_mut().enumerate() {
        list.extend(rows.values().map(|r| r.standings.map(|s| s[i])));
    }
    tx.execute(
        "INSERT INTO team_seasons
             (season, team, name, conference, division, source_id,
              games_played, wins, losses, ot_losses, points)
         SELECT $1::int2, t.* FROM UNNEST(
             $2::text[], $3::text[], $4::text[], $5::text[], $6::text[],
             $7::int2[], $8::int2[], $9::int2[], $10::int2[], $11::int2[]
         ) AS t
         ON CONFLICT (season, team) DO UPDATE SET
             name = EXCLUDED.name,
             conference = EXCLUDED.conference,
             division = EXCLUDED.division,
             source_id = EXCLUDED.source_id,
             games_played = COALESCE(EXCLUDED.games_played, team_seasons.games_played),
             wins = COALESCE(EXCLUDED.wins, team_seasons.wins),
             losses = COALESCE(EXCLUDED.losses, team_seasons.losses),
             ot_losses = COALESCE(EXCLUDED.ot_losses, team_seasons.ot_losses),
             points = COALESCE(EXCLUDED.points, team_seasons.points)
         WHERE EXCLUDED.source_id IS NOT NULL OR team_seasons.source_id IS NULL",
        &[
            &year(season),
            &codes,
            &names,
            &conferences,
            &divisions,
            &sources,
            &standings[0],
            &standings[1],
            &standings[2],
            &standings[3],
            &standings[4],
        ],
    )
    .await?;
    Ok(())
}

/// Upserts players. A name or position only changes when the load is for the
/// player's latest season seen so far.
async fn upsert_players<'a>(
    tx: &Transaction<'_>,
    season: Season,
    players: impl Iterator<Item = &'a PlayerInfo>,
) -> Result<(), DbError> {
    let unique: BTreeMap<i32, &PlayerInfo> = players
        .map(|p| Ok((player_id(p)?, p)))
        .collect::<Result<_, DbError>>()?;
    let ids: Vec<i32> = unique.keys().copied().collect();
    let names: Vec<&str> = unique.values().map(|p| p.name.as_str()).collect();
    let positions: Vec<&str> = unique.values().map(|p| p.position.code()).collect();
    tx.execute(
        "INSERT INTO players (id, name, position, last_season)
         SELECT t.id, t.name, t.position, $4::int2
         FROM UNNEST($1::int4[], $2::text[], $3::text[]) AS t (id, name, position)
         ON CONFLICT (id) DO UPDATE SET
             name = EXCLUDED.name,
             position = EXCLUDED.position,
             last_season = EXCLUDED.last_season,
             updated_at = now()
         WHERE EXCLUDED.last_season >= players.last_season",
        &[&ids, &names, &positions, &year(season)],
    )
    .await?;
    Ok(())
}

async fn upsert_games(
    tx: &Transaction<'_>,
    season: Season,
    game_type: GameType,
    games: &[Game],
) -> Result<(), DbError> {
    let ids: Vec<i32> = games
        .iter()
        .map(|g| game_id(g.id))
        .collect::<Result<_, _>>()?;
    let dates: Vec<NaiveDate> = games.iter().map(|g| g.date).collect();
    let home: Vec<&str> = games.iter().map(|g| g.home.as_str()).collect();
    let away: Vec<&str> = games.iter().map(|g| g.away.as_str()).collect();
    let goals = |pick: fn((u16, u16)) -> u16| -> Result<Vec<Option<i16>>, DbError> {
        games
            .iter()
            .map(|g| {
                g.score
                    .map(|s| {
                        i16::try_from(pick(s))
                            .map_err(|_| DbError::Invalid(format!("score in game {}", g.id)))
                    })
                    .transpose()
            })
            .collect()
    };
    let home_goals = goals(|s| s.0)?;
    let away_goals = goals(|s| s.1)?;
    let decided: Vec<Option<&str>> = games
        .iter()
        .map(|g| g.decided_in.map(Decision::id))
        .collect();
    tx.execute(
        "INSERT INTO games (id, season, game_type, date, home_team, away_team,
                            home_goals, away_goals, decided_in)
         SELECT t.id, $1::int2, $2::text, t.date, t.home, t.away, t.hg, t.ag, t.decided
         FROM UNNEST($3::int4[], $4::date[], $5::text[], $6::text[], $7::int2[], $8::int2[],
                     $9::text[]) AS t (id, date, home, away, hg, ag, decided)
         ON CONFLICT (id) DO UPDATE SET
             season = EXCLUDED.season,
             game_type = EXCLUDED.game_type,
             date = EXCLUDED.date,
             home_team = EXCLUDED.home_team,
             away_team = EXCLUDED.away_team,
             home_goals = EXCLUDED.home_goals,
             away_goals = EXCLUDED.away_goals,
             decided_in = EXCLUDED.decided_in",
        &[
            &year(season),
            &game_type.id(),
            &ids,
            &dates,
            &home,
            &away,
            &home_goals,
            &away_goals,
            &decided,
        ],
    )
    .await?;
    Ok(())
}

/// Replaces a source's season totals with sums over every game it has that season.
async fn roll_up(
    tx: &Transaction<'_>,
    run: i64,
    source: &str,
    season: Season,
    game_type: GameType,
) -> Result<(), DbError> {
    let params: [&(dyn ToSql + Sync); 4] = [&source, &year(season), &game_type.id(), &run];
    let scope_params = &params[..3];
    let scope = "g.source_id = $1::text AND g.season = $2::int2 AND g.game_type = $3::text";
    let latest = "ORDER BY g.game_date DESC, g.game_id DESC";
    tx.execute(
        "DELETE FROM skater_season_stats
         WHERE source_id = $1::text AND season = $2::int2 AND game_type = $3::text
",
        scope_params,
    )
    .await?;
    tx.execute(
        &format!(
            "INSERT INTO skater_season_stats
                 (source_id, season, game_type, situation, player_id, team, position, origin,
                  ingest_run_id, games_played, {cols}, {off})
             SELECT g.source_id, g.season, g.game_type, g.situation, g.player_id,
                    (array_agg(g.team {latest}))[1], (array_agg(g.position {latest}))[1],
                    'derived', $4::int8, count(*)::int2, {sums}, {off_sums}
             FROM skater_game_stats g
             WHERE {scope}
             GROUP BY g.source_id, g.season, g.game_type, g.situation, g.player_id",
            cols = columns::names(&SKATER),
            off = columns::names(&OFF_ICE),
            sums = columns::sums(&SKATER, Use::Store),
            off_sums = columns::off_ice_sums(Use::Store),
        ),
        &params,
    )
    .await?;
    tx.execute(
        "DELETE FROM team_season_stats
         WHERE source_id = $1::text AND season = $2::int2 AND game_type = $3::text
",
        scope_params,
    )
    .await?;
    tx.execute(
        &format!(
            "INSERT INTO team_season_stats
                 (source_id, season, game_type, situation, team, origin, ingest_run_id,
                  games_played, {cols})
             SELECT g.source_id, g.season, g.game_type, g.situation, g.team,
                    'derived', $4::int8, count(*)::int2, {sums}
             FROM team_game_stats g
             WHERE {scope}
             GROUP BY g.source_id, g.season, g.game_type, g.situation, g.team",
            cols = columns::names(&TEAM),
            sums = columns::sums(&TEAM, Use::Store),
        ),
        &params,
    )
    .await?;
    Ok(())
}

/// Records what the source now covers and marks the run a success, inside the load's
/// transaction, so both appear exactly when the data does.
async fn finish(
    tx: &Transaction<'_>,
    source: &str,
    season: Season,
    game_type: GameType,
    grain: Grain,
    report: WriteReport,
) -> Result<(), DbError> {
    let params: [&(dyn ToSql + Sync); 5] = [
        &source,
        &year(season),
        &game_type.id(),
        &grain.id(),
        &report.run,
    ];
    let updated = tx
        .execute(
            "INSERT INTO coverage
                 (source_id, season, game_type, grain, situations, skater_rows, team_rows,
                  first_game_date, last_game_date, ingest_run_id, updated_at)
             SELECT $1::text, $2::int2, $3::text, $4::text, s.situations, s.n, t.n,
                    g.first, g.last, $5::int8, now()
             FROM (SELECT array_agg(DISTINCT situation::text ORDER BY situation::text) AS situations,
                          count(*)::int4 AS n
                   FROM skater_season_stats
                   WHERE source_id = $1::text AND season = $2::int2 AND game_type = $3::text) s,
                  (SELECT count(*)::int4 AS n FROM team_season_stats
                   WHERE source_id = $1::text AND season = $2::int2 AND game_type = $3::text) t,
                  (SELECT min(game_date) AS first, max(game_date) AS last FROM skater_game_stats
                   WHERE $4::text = 'game'
                     AND source_id = $1::text AND season = $2::int2 AND game_type = $3::text) g
             WHERE s.n > 0
             ON CONFLICT (source_id, season, game_type) DO UPDATE SET
                 grain = EXCLUDED.grain,
                 situations = EXCLUDED.situations,
                 skater_rows = EXCLUDED.skater_rows,
                 team_rows = EXCLUDED.team_rows,
                 first_game_date = EXCLUDED.first_game_date,
                 last_game_date = EXCLUDED.last_game_date,
                 ingest_run_id = EXCLUDED.ingest_run_id,
                 updated_at = EXCLUDED.updated_at",
            &params,
        )
        .await?;
    if updated == 0 {
        return Err(DbError::Invalid(format!(
            "the load left no skater rows for {source} in the {season}"
        )));
    }
    let rows = i32::try_from(report.skater_rows + report.team_rows).unwrap_or(i32::MAX);
    tx.execute(
        "UPDATE ingest_runs SET status = 'succeeded', finished_at = now(), rows_written = $2::int4
         WHERE id = $1::int8",
        &[&report.run, &rows],
    )
    .await?;
    Ok(())
}

/// Bulk-loads rows with binary `COPY`. Every row must have the same shape.
async fn copy(
    tx: &Transaction<'_>,
    table: &str,
    columns: &str,
    rows: &[Vec<Cell<'_>>],
) -> Result<(), DbError> {
    let Some(first) = rows.first() else {
        return Ok(());
    };
    let types: Vec<_> = first.iter().map(Cell::ty).collect();
    let sink = tx
        .copy_in(&format!(
            "COPY {table} ({columns}) FROM STDIN (FORMAT binary)"
        ))
        .await?;
    let writer = BinaryCopyInWriter::new(sink, &types);
    pin_mut!(writer);
    let mut values: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(types.len());
    for row in rows {
        values.clear();
        values.extend(row.iter().map(|c| c as &(dyn ToSql + Sync)));
        writer.as_mut().write(&values).await?;
    }
    writer.finish().await?;
    Ok(())
}

fn stat_cells(
    row: &mut Vec<Cell<'_>>,
    columns: &[Column],
    values: &[f64],
    grain: Grain,
) -> Result<(), DbError> {
    for (column, value) in columns.iter().zip(values) {
        row.push(columns::cell(*column, grain, Some(*value))?);
    }
    Ok(())
}

fn off_ice_cells(
    row: &mut Vec<Cell<'_>>,
    stats: &SkaterStats,
    grain: Grain,
) -> Result<(), DbError> {
    let values = columns::off_ice_values(stats.off_ice);
    for (i, column) in OFF_ICE.iter().enumerate() {
        row.push(columns::cell(*column, grain, values.map(|v| v[i]))?);
    }
    Ok(())
}

#[allow(clippy::cast_possible_wrap)] // Seasons are at most 2100.
const fn year(season: Season) -> i16 {
    season.start_year() as i16
}

fn player_id(player: &PlayerInfo) -> Result<i32, DbError> {
    i32::try_from(player.id.0).map_err(|_| DbError::Invalid(format!("player id {}", player.id)))
}

fn game_id(id: u32) -> Result<i32, DbError> {
    i32::try_from(id).map_err(|_| DbError::Invalid(format!("game id {id}")))
}

fn games(played: u32) -> Result<i16, DbError> {
    i16::try_from(played).map_err(|_| DbError::Invalid(format!("{played} games played")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use iceplot_core::{PlayerId, Position};

    fn team(code: &str) -> TeamCode {
        TeamCode::parse(code).unwrap()
    }

    fn logs() -> GameLogs {
        let date = NaiveDate::from_ymd_opt(2024, 10, 8).unwrap();
        GameLogs {
            season: Some(Season::new(2024).unwrap()),
            games: vec![Game {
                id: 2_024_020_001,
                date,
                home: team("TOR"),
                away: team("MTL"),
                score: Some((3, 2)),
                decided_in: Some(Decision::Overtime),
            }],
            skaters: vec![SkaterGame {
                game_id: 2_024_020_001,
                situation: Situation::All,
                player: PlayerInfo {
                    id: PlayerId(8_479_318),
                    name: "Auston Matthews".into(),
                    team: team("TOR"),
                    position: Position::Center,
                },
                stats: SkaterStats::default(),
            }],
            ..GameLogs::default()
        }
    }

    #[test]
    fn accepts_a_consistent_batch() {
        assert_eq!(validate(&logs()).unwrap().start_year(), 2024);
    }

    #[test]
    fn rejects_batches_that_break_the_model() {
        let mut no_season = logs();
        no_season.season = None;
        let mut no_games = logs();
        no_games.games.clear();
        let mut unknown_game = logs();
        unknown_game.skaters[0].game_id = 1;
        let mut wrong_team = logs();
        wrong_team.skaters[0].player.team = team("BOS");
        let mut twice = logs();
        twice.skaters.push(twice.skaters[0].clone());
        let mut same_teams = logs();
        same_teams.games[0].away = team("TOR");
        let mut repeated_game = logs();
        repeated_game.games.push(repeated_game.games[0].clone());
        for (case, batch) in [
            ("season", no_season),
            ("at least one game", no_games),
            ("not in the batch", unknown_game),
            ("did not play", wrong_team),
            ("two all lines", twice),
            ("at home and away", same_teams),
            ("listed twice", repeated_game),
        ] {
            let error = validate(&batch).unwrap_err().to_string();
            assert!(error.contains(case), "{case}: {error}");
        }
    }
}
