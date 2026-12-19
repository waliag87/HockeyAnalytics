//! A season's game logs: MoneyPuck's per-game counts, with results and team names
//! from the NHL.
//!
//! One pass downloads everything a season needs and returns one batch per game type
//! that has skater lines: the regular season, then the playoffs if MoneyPuck's file
//! has them (its season downloads so far hold regular-season games only, so playoffs
//! are skipped with a warning). The NHL enrichments are best
//! effort: without them games load with no final score and teams keep their
//! built-in names.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use iceplot_core::game_logs::{Game, GameLogs, SkaterGame, TeamGame};
use iceplot_core::snapshot::TeamSeason;
use iceplot_core::{GameType, Season, TeamCode, TeamInfo};

use crate::moneypuck::{self, GameSide, SkaterGameRecord, TeamGameRecord};
use crate::nhl::{self, ScheduledGame};
use crate::pipeline::{restore_names, standings};
use crate::{Fetch, SourceError};

/// Downloads one season's game logs from MoneyPuck.
pub async fn moneypuck_season<F: Fetch>(
    fetch: &F,
    season: Season,
) -> Result<Vec<GameLogs>, SourceError> {
    let team_rows = moneypuck::parse_team_games(
        &fetch.fetch_text(&moneypuck::team_games_url()).await?,
        season,
    )?;
    if team_rows.is_empty() {
        return Err(SourceError::Empty {
            source_name: moneypuck::NAME,
            what: format!("team games in {season}"),
        });
    }
    // The unzipped file runs to 170 MB; it is let go as soon as it is read.
    let mut skater_rows = {
        let zipped = fetch
            .fetch_bytes(&moneypuck::skater_games_url(season))
            .await?;
        moneypuck::parse_skater_games(&moneypuck::unzip_csv(&zipped)?)?
    };
    // A season's file should hold only that season; anything else is not ours to load.
    skater_rows.retain(|r| r.game.game_id / 1_000_000 == u32::from(season.start_year()));

    let codes: BTreeSet<TeamCode> = team_rows.iter().map(|r| r.record.team).collect();
    let codes: Vec<TeamCode> = codes.into_iter().collect();
    restore_names(
        fetch,
        season,
        &codes,
        skater_rows.iter_mut().map(|r| &mut r.record.player),
    )
    .await;
    let schedule = schedule(fetch, season, &codes).await;
    let teams = match standings(fetch, season).await {
        Ok(teams) => teams,
        Err(error) => {
            tracing::warn!(%season, %error, "standings unavailable; using built-in team names");
            Vec::new()
        }
    };

    let mut batches = Vec::new();
    for game_type in GameType::ALL {
        let logs = assemble(
            season,
            game_type,
            &team_rows,
            &skater_rows,
            &schedule,
            &teams,
        );
        if logs.games.is_empty() {
            continue;
        }
        if logs.skaters.is_empty() {
            // Team rows with no skater lines: the skater file has not caught up yet.
            tracing::warn!(
                %season,
                game_type = game_type.id(),
                games = logs.games.len(),
                "MoneyPuck has team rows but no skater lines for these games; skipped for now"
            );
            continue;
        }
        batches.push(logs);
    }
    if batches.is_empty() {
        return Err(SourceError::Empty {
            source_name: moneypuck::NAME,
            what: format!("skater game lines in {season}"),
        });
    }
    Ok(batches)
}

/// Every regular-season and playoff game of the season, by id, from each club's
/// schedule. Clubs whose schedule cannot be read are skipped.
async fn schedule<F: Fetch>(
    fetch: &F,
    season: Season,
    codes: &[TeamCode],
) -> HashMap<u32, ScheduledGame> {
    let mut games = HashMap::new();
    for &code in codes {
        match fetch
            .fetch_text(&nhl::club_schedule_url(code, season))
            .await
            .map_err(SourceError::from)
            .and_then(|body| nhl::parse_club_schedule(&body))
        {
            Ok(list) => games.extend(list.into_iter().map(|g| (g.id, g))),
            Err(error) => tracing::warn!(%code, %season, %error, "no results from this schedule"),
        }
    }
    games
}

/// One game type's batch from rows already downloaded.
fn assemble(
    season: Season,
    game_type: GameType,
    team_rows: &[TeamGameRecord],
    skater_rows: &[SkaterGameRecord],
    schedule: &HashMap<u32, ScheduledGame>,
    teams: &[TeamSeason],
) -> GameLogs {
    // Each game, from whichever side's row comes first.
    let mut sides: BTreeMap<u32, GameSide> = BTreeMap::new();
    for row in team_rows.iter().filter(|r| r.game.game_type == game_type) {
        sides.entry(row.game.game_id).or_insert(row.game);
    }
    let games: Vec<Game> = sides
        .values()
        .map(|side| {
            let (home, away) = if side.home {
                (side.team, side.opponent)
            } else {
                (side.opponent, side.team)
            };
            // The NHL's result counts only if it agrees on who played where.
            let result = schedule
                .get(&side.game_id)
                .filter(|g| g.home == home && g.away == away);
            Game {
                id: side.game_id,
                date: side.date,
                home,
                away,
                score: result.and_then(|g| g.score),
                decided_in: result.and_then(|g| g.decided_in),
            }
        })
        .collect();
    let in_batch = |game_id: u32, team: TeamCode| {
        sides
            .get(&game_id)
            .is_some_and(|s| s.team == team || s.opponent == team)
    };

    let team_games = team_rows
        .iter()
        .filter(|r| r.game.game_type == game_type)
        .map(|r| TeamGame {
            game_id: r.game.game_id,
            situation: r.record.situation,
            team: r.record.team,
            stats: r.record.stats.clone(),
        })
        .collect();
    let mut dropped = 0usize;
    let skaters = skater_rows
        .iter()
        .filter(|r| r.game.game_type == game_type)
        .filter(|r| {
            let keep = in_batch(r.game.game_id, r.record.player.team);
            dropped += usize::from(!keep);
            keep
        })
        .map(|r| SkaterGame {
            game_id: r.game.game_id,
            situation: r.record.situation,
            player: r.record.player.clone(),
            stats: r.record.stats.clone(),
        })
        .collect();
    if dropped > 0 {
        tracing::warn!(%season, ?game_type, dropped, "skater lines for games MoneyPuck has no team rows for");
    }

    // Name every team that played, with the NHL's names where it has them.
    let codes: BTreeSet<TeamCode> = games.iter().flat_map(|g| [g.home, g.away]).collect();
    let teams = codes
        .into_iter()
        .map(|code| {
            teams
                .iter()
                .find(|t| t.info.code == code)
                .cloned()
                .unwrap_or_else(|| TeamSeason {
                    info: TeamInfo::fallback(code),
                    standings: None,
                })
        })
        .collect();

    GameLogs {
        season: Some(season),
        game_type,
        teams,
        games,
        skaters,
        team_games,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::Write as _;
    use std::sync::Mutex;

    use iceplot_core::Situation;
    use iceplot_core::game_logs::Decision;
    use url::Url;

    use super::*;
    use crate::FetchError;

    const TEAM_GAMES: &str = include_str!("../tests/fixtures/moneypuck_team_games.csv");
    const SKATER_GAMES: &str = include_str!("../tests/fixtures/moneypuck_skater_games.csv");

    /// Serves canned bodies by URL; everything else is a 404.
    #[derive(Default)]
    struct Pages {
        bodies: HashMap<String, Vec<u8>>,
        asked: Mutex<Vec<String>>,
    }

    impl Pages {
        fn with(mut self, url: &Url, body: impl Into<Vec<u8>>) -> Self {
            self.bodies.insert(url.to_string(), body.into());
            self
        }
    }

    impl Fetch for Pages {
        fn fetch_text(&self, url: &Url) -> impl Future<Output = Result<String, FetchError>> + Send {
            let body = self.fetch_bytes(url);
            async move { body.await.map(|b| String::from_utf8(b).unwrap()) }
        }

        fn fetch_bytes(
            &self,
            url: &Url,
        ) -> impl Future<Output = Result<Vec<u8>, FetchError>> + Send {
            self.asked.lock().unwrap().push(url.to_string());
            std::future::ready(self.bodies.get(url.as_str()).cloned().ok_or_else(|| {
                FetchError::Status {
                    url: url.clone(),
                    status: 404,
                }
            }))
        }
    }

    fn zipped(csv: &str) -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut buffer);
        zip.start_file("2024.csv", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(csv.as_bytes()).unwrap();
        zip.finish().unwrap();
        buffer.into_inner()
    }

    fn code(c: &str) -> TeamCode {
        TeamCode::parse(c).unwrap()
    }

    /// McDavid's first game, moved into Buffalo's opener so it joins a game in the batch.
    /// With `playoffs`, his second game moves into a playoff game; otherwise it has no
    /// team rows and must be dropped.
    fn pages(season: Season, playoffs: bool) -> Pages {
        let mut skaters = SKATER_GAMES.replace(
            ",2024020008,EDM,WPG,HOME,20241009,",
            ",2024020001,BUF,NJD,HOME,20241004,",
        );
        if playoffs {
            skaters = skaters.replace(
                ",2024020036,EDM,CHI,HOME,20241012,",
                ",2024030111,TOR,OTT,HOME,20250420,",
            );
        }
        let schedule = r#"{"games": [
            {"id": 2024020001, "gameType": 2, "gameDate": "2024-10-04", "gameState": "OFF",
             "homeTeam": {"abbrev": "BUF", "score": 1}, "awayTeam": {"abbrev": "NJD", "score": 4},
             "gameOutcome": {"lastPeriodType": "REG"}},
            {"id": 2024030111, "gameType": 3, "gameDate": "2025-04-20", "gameState": "OFF",
             "homeTeam": {"abbrev": "OTT", "score": 2}, "awayTeam": {"abbrev": "TOR", "score": 6},
             "gameOutcome": {"lastPeriodType": "OT"}}
        ]}"#;
        Pages::default()
            .with(&moneypuck::team_games_url(), TEAM_GAMES)
            .with(&moneypuck::skater_games_url(season), zipped(&skaters))
            .with(&nhl::club_schedule_url(code("BUF"), season), schedule)
            .with(&nhl::club_schedule_url(code("TOR"), season), schedule)
    }

    #[tokio::test]
    async fn builds_a_batch_per_game_type_with_results() {
        let season = Season::new(2024).unwrap();
        let fetch = pages(season, true);
        let batches = moneypuck_season(&fetch, season).await.unwrap();
        assert_eq!(batches.len(), 2);

        let regular = &batches[0];
        assert_eq!(
            (regular.season, regular.game_type),
            (Some(season), GameType::Regular)
        );
        assert_eq!(
            regular.games,
            [Game {
                id: 2_024_020_001,
                date: chrono::NaiveDate::from_ymd_opt(2024, 10, 4).unwrap(),
                home: code("BUF"),
                away: code("NJD"),
                score: Some((1, 4)),
                decided_in: Some(Decision::Regulation),
            }]
        );
        assert_eq!(regular.team_games.len(), 8);
        // Only the moved game survives, in its four kept situations.
        assert_eq!(regular.skaters.len(), 4);
        assert!(regular.skaters.iter().all(|s| s.game_id == 2_024_020_001));
        assert!(
            regular
                .skaters
                .iter()
                .any(|s| s.situation == Situation::FiveOnFour && s.stats.toi_seconds == 120.0)
        );
        // Without standings, both teams get their built-in names.
        let names: Vec<&str> = regular.teams.iter().map(|t| t.info.name.as_str()).collect();
        assert_eq!(names, ["Buffalo Sabres", "New Jersey Devils"]);

        let playoffs = &batches[1];
        assert_eq!(playoffs.game_type, GameType::Playoffs);
        let game = &playoffs.games[0];
        assert_eq!((game.home.as_str(), game.away.as_str()), ("TOR", "OTT"));
        // The schedule's result names the teams the other way round, so it is not used.
        assert_eq!((game.score, game.decided_in), (None, None));
        assert_eq!(playoffs.skaters.len(), 4);
        assert!(
            playoffs
                .skaters
                .iter()
                .all(|s| s.player.team.as_str() == "TOR")
        );
    }

    #[tokio::test]
    async fn leaves_out_game_types_without_skater_lines() {
        let season = Season::new(2024).unwrap();
        let batches = moneypuck_season(&pages(season, false), season)
            .await
            .unwrap();
        // The playoff game has team rows only; McDavid's unmatched game is dropped.
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].game_type, GameType::Regular);
        assert_eq!(batches[0].skaters.len(), 4);
    }

    #[tokio::test]
    async fn fails_when_no_game_type_has_skater_lines() {
        let season = Season::new(2024).unwrap();
        let fetch = Pages::default()
            .with(&moneypuck::team_games_url(), TEAM_GAMES)
            .with(&moneypuck::skater_games_url(season), zipped(SKATER_GAMES));
        let err = moneypuck_season(&fetch, season).await.unwrap_err();
        assert!(err.to_string().contains("skater game lines in"), "{err}");
    }

    #[tokio::test]
    async fn fails_when_moneypuck_has_no_games_for_the_season() {
        let fetch = pages(Season::new(2019).unwrap(), false);
        let err = moneypuck_season(&fetch, Season::new(2019).unwrap())
            .await
            .unwrap_err();
        assert!(err.to_string().contains("team games in"), "{err}");
    }

    #[tokio::test]
    async fn fails_without_the_skater_download() {
        let season = Season::new(2024).unwrap();
        let fetch = Pages::default().with(&moneypuck::team_games_url(), TEAM_GAMES);
        let err = moneypuck_season(&fetch, season).await.unwrap_err();
        assert!(matches!(
            err,
            SourceError::Fetch(FetchError::Status { status: 404, .. })
        ));
    }
}
