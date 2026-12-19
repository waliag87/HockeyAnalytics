//! MoneyPuck's downloads: season summaries and game-by-game logs.
//!
//! MoneyPuck publishes CSVs for skaters and teams, per season and per game, with a
//! row per situation (`all`, `5on5`, `5on4`, `4on5`, `other`). We keep the first four.
//! Data is free for non-commercial use with attribution to MoneyPuck.com, and only
//! the files listed on its data page may be downloaded without asking first.

use chrono::NaiveDate;
use iceplot_core::{
    GameType, OffIce, PlayerId, PlayerInfo, Season, Situation, SkaterRecord, SkaterStats,
    SourceAttribution, TeamCode, TeamRecord, TeamStats,
};
use url::Url;

use crate::SourceError;
use crate::table::{Col, RowRef, Table, TableError};

pub const NAME: &str = "MoneyPuck";
const BASE: &str = "https://moneypuck.com/moneypuck/playerData/seasonSummary/";

pub fn attribution() -> SourceAttribution {
    SourceAttribution {
        name: "MoneyPuck.com".into(),
        url: "https://moneypuck.com/data.htm".into(),
    }
}

fn season_url(season: Season, file: &str) -> Url {
    // The base is a constant, valid URL; joining a relative path cannot fail.
    Url::parse(BASE)
        .and_then(|base| base.join(&format!("{}/regular/{file}", season.start_year())))
        .unwrap_or_else(|_| unreachable!("constant MoneyPuck URL is valid"))
}

pub fn skaters_url(season: Season) -> Url {
    season_url(season, "skaters.csv")
}

pub fn teams_url(season: Season) -> Url {
    season_url(season, "teams.csv")
}

/// Maps MoneyPuck's situation labels; `other` (3v3, 6v5 …) is dropped.
fn situation(raw: &str) -> Option<Situation> {
    match raw {
        "all" => Some(Situation::All),
        "5on5" => Some(Situation::FiveOnFive),
        "5on4" => Some(Situation::FiveOnFour),
        "4on5" => Some(Situation::FourOnFive),
        _ => None,
    }
}

pub fn parse_skaters(csv: &str) -> Result<Vec<SkaterRecord>, SourceError> {
    parse_skaters_table(&Table::from_csv(csv).map_err(SourceError::table(NAME))?)
        .map_err(SourceError::table(NAME))
}

fn parse_skaters_table(table: &Table) -> Result<Vec<SkaterRecord>, TableError> {
    let cols = SkaterColumns::locate(table, "team")?;
    let gp = table.col("games_played")?;
    let mut records = Vec::with_capacity(table.len());
    for row in table.rows() {
        if let Some(record) = cols.read(&row, row.u32(gp)?)? {
            records.push(record);
        }
    }
    Ok(records)
}

/// Where the skater columns sit. Season files and game files share them, except
/// that game files call the team `playerTeam` and have no games-played count.
struct SkaterColumns {
    id: Col,
    name: Col,
    team: Col,
    position: Col,
    situation: Col,
    toi: Col,
    individual: [Col; 14],
    on_ice: [Col; 12],
    off_ice: [Col; 4],
}

impl SkaterColumns {
    fn locate(table: &Table, team: &str) -> Result<Self, TableError> {
        let c = |name: &str| table.col(name);
        Ok(Self {
            id: c("playerId")?,
            name: c("name")?,
            team: c(team)?,
            position: c("position")?,
            situation: c("situation")?,
            toi: c("icetime")?,
            individual: [
                c("I_F_goals")?,
                c("I_F_primaryAssists")?,
                c("I_F_secondaryAssists")?,
                c("I_F_shotsOnGoal")?,
                c("I_F_shotAttempts")?,
                c("I_F_xGoals")?,
                c("I_F_hits")?,
                c("I_F_takeaways")?,
                c("I_F_giveaways")?,
                c("shotsBlockedByPlayer")?,
                c("penalties")?,
                c("penaltiesDrawn")?,
                c("faceoffsWon")?,
                c("faceoffsLost")?,
            ],
            on_ice: [
                c("OnIce_F_shotAttempts")?,
                c("OnIce_A_shotAttempts")?,
                c("OnIce_F_shotsOnGoal")?,
                c("OnIce_A_shotsOnGoal")?,
                c("OnIce_F_goals")?,
                c("OnIce_A_goals")?,
                c("OnIce_F_xGoals")?,
                c("OnIce_A_xGoals")?,
                c("OnIce_F_highDangerShots")?,
                c("OnIce_A_highDangerShots")?,
                c("I_F_oZoneShiftStarts")?,
                c("I_F_dZoneShiftStarts")?,
            ],
            off_ice: [
                c("OffIce_F_shotAttempts")?,
                c("OffIce_A_shotAttempts")?,
                c("OffIce_F_xGoals")?,
                c("OffIce_A_xGoals")?,
            ],
        })
    }

    /// The row as a record, or `None` for a situation we do not keep.
    fn read(
        &self,
        row: &RowRef<'_>,
        games_played: u32,
    ) -> Result<Option<SkaterRecord>, TableError> {
        let Some(situation) = situation(row.text(self.situation)) else {
            return Ok(None);
        };
        let read = |cols: &[Col]| -> Result<Vec<f64>, TableError> {
            cols.iter().map(|&col| row.f64(col)).collect()
        };
        let [
            g,
            a1,
            a2,
            sog,
            ica,
            ixg,
            hits,
            tk,
            gv,
            blk,
            pen,
            pend,
            fow,
            fol,
        ] = read(&self.individual)?[..]
        else {
            unreachable!("fixed-size column list")
        };
        let [cf, ca, sf, sa, gf, ga, xgf, xga, hdcf, hdca, ozs, dzs] = read(&self.on_ice)?[..]
        else {
            unreachable!("fixed-size column list")
        };
        let [off_cf, off_ca, off_xgf, off_xga] = read(&self.off_ice)?[..] else {
            unreachable!("fixed-size column list")
        };
        Ok(Some(SkaterRecord {
            player: player_info(row, self.id, self.name, self.team, self.position)?,
            situation,
            stats: SkaterStats {
                games_played,
                toi_seconds: row.f64(self.toi)?,
                goals: g,
                primary_assists: a1,
                secondary_assists: a2,
                shots_on_goal: sog,
                shot_attempts: ica,
                ixg,
                hits,
                takeaways: tk,
                giveaways: gv,
                blocks: blk,
                penalties_taken: pen,
                penalties_drawn: pend,
                faceoffs_won: fow,
                faceoffs_lost: fol,
                cf,
                ca,
                sf,
                sa,
                gf,
                ga,
                xgf,
                xga,
                hdcf,
                hdca,
                oz_starts: ozs,
                dz_starts: dzs,
                off_ice: Some(OffIce {
                    cf: off_cf,
                    ca: off_ca,
                    xgf: off_xgf,
                    xga: off_xga,
                }),
            },
        }))
    }
}

fn player_info(
    row: &RowRef<'_>,
    id: Col,
    name: Col,
    team: Col,
    position: Col,
) -> Result<PlayerInfo, TableError> {
    Ok(PlayerInfo {
        id: PlayerId(row.u32(id)?),
        name: row.text(name).to_owned(),
        team: TeamCode::parse(row.text(team)).map_err(|e| row.invalid(e.to_string()))?,
        position: row
            .text(position)
            .parse()
            .map_err(|e: iceplot_core::DomainError| row.invalid(e.to_string()))?,
    })
}

pub fn parse_teams(csv: &str) -> Result<Vec<TeamRecord>, SourceError> {
    parse_teams_table(&Table::from_csv(csv).map_err(SourceError::table(NAME))?)
        .map_err(SourceError::table(NAME))
}

fn parse_teams_table(table: &Table) -> Result<Vec<TeamRecord>, TableError> {
    let cols = TeamColumns::locate(table)?;
    let gp = table.col("games_played")?;
    let mut records = Vec::with_capacity(table.len());
    for row in table.rows() {
        if let Some(record) = cols.read(&row, row.u32(gp)?)? {
            records.push(record);
        }
    }
    Ok(records)
}

/// Where the team columns sit, in season files and the game-by-game file alike.
struct TeamColumns {
    team: Col,
    situation: Col,
    toi: Col,
    counts: [Col; 10],
}

impl TeamColumns {
    fn locate(table: &Table) -> Result<Self, TableError> {
        let c = |name: &str| table.col(name);
        Ok(Self {
            team: c("team")?,
            situation: c("situation")?,
            toi: c("iceTime")?,
            counts: [
                c("goalsFor")?,
                c("goalsAgainst")?,
                c("xGoalsFor")?,
                c("xGoalsAgainst")?,
                c("shotAttemptsFor")?,
                c("shotAttemptsAgainst")?,
                c("shotsOnGoalFor")?,
                c("shotsOnGoalAgainst")?,
                c("highDangerShotsFor")?,
                c("highDangerShotsAgainst")?,
            ],
        })
    }

    fn read(&self, row: &RowRef<'_>, games_played: u32) -> Result<Option<TeamRecord>, TableError> {
        let Some(situation) = situation(row.text(self.situation)) else {
            return Ok(None);
        };
        let values: Vec<f64> = self
            .counts
            .iter()
            .map(|&col| row.f64(col))
            .collect::<Result<_, _>>()?;
        let [gf, ga, xgf, xga, cf, ca, sf, sa, hdcf, hdca] = values[..] else {
            unreachable!("fixed-size column list")
        };
        Ok(Some(TeamRecord {
            team: team_code(row, self.team)?,
            situation,
            stats: TeamStats {
                games_played,
                toi_seconds: row.f64(self.toi)?,
                gf,
                ga,
                xgf,
                xga,
                cf,
                ca,
                sf,
                sa,
                hdcf,
                hdca,
            },
        }))
    }
}

fn team_code(row: &RowRef<'_>, col: Col) -> Result<TeamCode, TableError> {
    TeamCode::parse(row.text(col)).map_err(|e| row.invalid(e.to_string()))
}

// ---- Game by game -------------------------------------------------------------

/// Every team's game logs since 2008, regular season and playoffs, in one file
/// (about 130 MB). MoneyPuck updates it daily.
pub fn team_games_url() -> Url {
    Url::parse("https://moneypuck.com/moneypuck/playerData/careers/gameByGame/all_teams.csv")
        .unwrap_or_else(|_| unreachable!("constant MoneyPuck URL is valid"))
}

/// One season's skater game logs, as a zipped CSV on MoneyPuck's download host.
pub fn skater_games_url(season: Season) -> Url {
    Url::parse(&format!(
        "https://peter-tanner.com/moneypuck/downloads/seasonPlayersSummary/skaters/{}.zip",
        season.start_year()
    ))
    .unwrap_or_else(|_| unreachable!("constant MoneyPuck URL is valid"))
}

/// The game a row belongs to, from the side of the row's team.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameSide {
    /// The NHL's game id, e.g. 2024020001.
    pub game_id: u32,
    pub game_type: GameType,
    pub date: NaiveDate,
    pub team: TeamCode,
    pub opponent: TeamCode,
    pub home: bool,
}

/// One team's counts in one game and situation.
#[derive(Debug, Clone, PartialEq)]
pub struct TeamGameRecord {
    pub game: GameSide,
    pub record: TeamRecord,
}

/// One skater's counts in one game and situation.
#[derive(Debug, Clone, PartialEq)]
pub struct SkaterGameRecord {
    pub game: GameSide,
    pub record: SkaterRecord,
}

/// The game type an NHL game id encodes (`2024020001`: season, type, number).
/// Preseason and exhibition games have none.
pub fn game_type_of(game_id: u32) -> Option<GameType> {
    match (game_id / 10_000) % 100 {
        2 => Some(GameType::Regular),
        3 => Some(GameType::Playoffs),
        _ => None,
    }
}

struct GameColumns {
    game_id: Col,
    date: Col,
    opponent: Col,
    venue: Col,
}

impl GameColumns {
    fn locate(table: &Table) -> Result<Self, TableError> {
        Ok(Self {
            game_id: table.col("gameId")?,
            date: table.col("gameDate")?,
            opponent: table.col("opposingTeam")?,
            venue: table.col("home_or_away")?,
        })
    }

    /// The game for a row, or `None` for a preseason game.
    fn read(&self, row: &RowRef<'_>, team: TeamCode) -> Result<Option<GameSide>, TableError> {
        let game_id = row.u32(self.game_id)?;
        let Some(game_type) = game_type_of(game_id) else {
            return Ok(None);
        };
        let date = NaiveDate::parse_from_str(row.text(self.date), "%Y%m%d")
            .map_err(|e| row.invalid(format!("game date `{}`: {e}", row.text(self.date))))?;
        let home = match row.text(self.venue) {
            "HOME" => true,
            "AWAY" => false,
            other => return Err(row.invalid(format!("home_or_away is `{other}`"))),
        };
        Ok(Some(GameSide {
            game_id,
            game_type,
            date,
            team,
            opponent: team_code(row, self.opponent)?,
            home,
        }))
    }
}

/// Team game logs for one season, read from [`team_games_url`]. Only that season's
/// rows are kept, as the file is read.
pub fn parse_team_games(csv: &str, season: Season) -> Result<Vec<TeamGameRecord>, SourceError> {
    let year = season.start_year().to_string();
    let table =
        Table::from_csv_where(csv, "season", |s| s == year).map_err(SourceError::table(NAME))?;
    parse_team_games_table(&table).map_err(SourceError::table(NAME))
}

fn parse_team_games_table(table: &Table) -> Result<Vec<TeamGameRecord>, TableError> {
    let cols = TeamColumns::locate(table)?;
    let game = GameColumns::locate(table)?;
    let mut records = Vec::with_capacity(table.len());
    for row in table.rows() {
        let Some(record) = cols.read(&row, 1)? else {
            continue;
        };
        if let Some(side) = game.read(&row, record.team)? {
            records.push(TeamGameRecord { game: side, record });
        }
    }
    Ok(records)
}

/// Skater game logs: one season's file from [`skater_games_url`], once unzipped, or
/// a player's career file. Each row's team is the one the skater played for that game.
pub fn parse_skater_games(csv: &str) -> Result<Vec<SkaterGameRecord>, SourceError> {
    let table = Table::from_csv(csv).map_err(SourceError::table(NAME))?;
    parse_skater_games_table(&table).map_err(SourceError::table(NAME))
}

fn parse_skater_games_table(table: &Table) -> Result<Vec<SkaterGameRecord>, TableError> {
    let cols = SkaterColumns::locate(table, "playerTeam")?;
    let game = GameColumns::locate(table)?;
    let mut records = Vec::with_capacity(table.len());
    for row in table.rows() {
        let Some(record) = cols.read(&row, 1)? else {
            continue;
        };
        if let Some(side) = game.read(&row, record.player.team)? {
            records.push(SkaterGameRecord { game: side, record });
        }
    }
    Ok(records)
}

/// The CSV inside one of MoneyPuck's zip downloads.
pub fn unzip_csv(bytes: &[u8]) -> Result<String, SourceError> {
    let bad = |e: &dyn std::fmt::Display| SourceError::format(NAME, format!("zip download: {e}"));
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| bad(&e))?;
    let index = (0..archive.len())
        .find(|&i| {
            archive
                .name_for_index(i)
                .is_some_and(|name| name.to_ascii_lowercase().ends_with(".csv"))
        })
        .ok_or_else(|| bad(&"the archive holds no CSV file"))?;
    let mut text = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_index(index).map_err(|e| bad(&e))?,
        &mut text,
    )
    .map_err(|e| bad(&e))?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iceplot_core::{Position, SkaterMetric};
    use pretty_assertions::assert_eq;

    const SKATERS: &str = include_str!("../tests/fixtures/moneypuck_skaters_2024.csv");
    const TEAMS: &str = include_str!("../tests/fixtures/moneypuck_teams_2024.csv");

    #[test]
    fn builds_season_urls() {
        let season = Season::new(2024).unwrap();
        assert_eq!(
            skaters_url(season).as_str(),
            "https://moneypuck.com/moneypuck/playerData/seasonSummary/2024/regular/skaters.csv"
        );
        assert!(
            teams_url(season)
                .as_str()
                .ends_with("/2024/regular/teams.csv")
        );
    }

    #[test]
    fn parses_real_skater_rows_and_drops_other_situation() {
        let records = parse_skaters(SKATERS).unwrap();
        // 3 players × 4 kept situations.
        assert_eq!(records.len(), 12);
        let mcdavid = records
            .iter()
            .find(|r| r.player.id == PlayerId(8_478_402) && r.situation == Situation::All)
            .unwrap();
        assert_eq!(mcdavid.player.name, "Connor McDavid");
        assert_eq!(mcdavid.player.team.as_str(), "EDM");
        assert_eq!(mcdavid.player.position, Position::Center);
        let s = &mcdavid.stats;
        assert_eq!((s.games_played, s.toi_seconds), (67, 88_566.0));
        assert_eq!(
            (s.goals, s.primary_assists, s.secondary_assists),
            (26.0, 50.0, 24.0)
        );
        assert_eq!(SkaterMetric::Points.compute(s), Some(100.0));
        assert_eq!((s.xgf, s.xga, s.ixg), (119.04, 61.73, 26.91));
        assert_eq!(
            (
                s.blocks,
                s.penalties_taken,
                s.penalties_drawn,
                s.faceoffs_won
            ),
            (18.0, 12.0, 23.0, 370.0)
        );
        assert_eq!((s.oz_starts, s.dz_starts), (289.0, 117.0));
        assert_eq!(
            s.off_ice,
            Some(OffIce {
                cf: s.off_ice.unwrap().cf,
                ca: s.off_ice.unwrap().ca,
                xgf: 104.57,
                xga: 123.01
            })
        );
    }

    #[test]
    fn parses_real_team_rows() {
        let records = parse_teams(TEAMS).unwrap();
        assert_eq!(records.len(), 8);
        let edm = records
            .iter()
            .find(|r| r.team.as_str() == "EDM" && r.situation == Situation::FiveOnFive)
            .unwrap();
        assert_eq!(edm.stats.games_played, 82);
        assert_eq!(edm.stats.toi_seconds, 247_104.0);
        assert_eq!(
            (edm.stats.gf, edm.stats.ga, edm.stats.xgf, edm.stats.xga),
            (168.0, 171.0, 189.29, 157.89)
        );
        assert_eq!((edm.stats.cf, edm.stats.hdcf), (4263.0, 176.0));
    }

    #[test]
    fn reports_missing_columns_by_name() {
        let err = parse_skaters("playerId,name\n1,X\n").unwrap_err();
        assert!(err.to_string().contains("missing column `team`"), "{err}");
    }

    #[test]
    fn reports_bad_cells_with_row_context() {
        let mut lines: Vec<String> = SKATERS.lines().map(str::to_owned).collect();
        lines[2] = lines[2].replacen(",TOR,", ",TORONTO,", 1);
        let err = parse_skaters(&lines.join("\n")).unwrap_err();
        assert!(err.to_string().contains("row 2"), "{err}");
    }

    const TEAM_GAMES: &str = include_str!("../tests/fixtures/moneypuck_team_games.csv");
    const SKATER_GAMES: &str = include_str!("../tests/fixtures/moneypuck_skater_games.csv");

    #[test]
    fn builds_game_log_urls() {
        assert!(
            team_games_url()
                .as_str()
                .ends_with("/gameByGame/all_teams.csv")
        );
        assert_eq!(
            skater_games_url(Season::new(2025).unwrap()).as_str(),
            "https://peter-tanner.com/moneypuck/downloads/seasonPlayersSummary/skaters/2025.zip"
        );
    }

    #[test]
    fn reads_game_types_from_game_ids() {
        assert_eq!(game_type_of(2_024_020_001), Some(GameType::Regular));
        assert_eq!(game_type_of(2_024_030_111), Some(GameType::Playoffs));
        assert_eq!(game_type_of(2_024_010_001), None);
    }

    #[test]
    fn keeps_one_seasons_team_games_with_both_sides() {
        let records = parse_team_games(TEAM_GAMES, Season::new(2024).unwrap()).unwrap();
        // Two games, two teams each, four kept situations; the 2023 game is skipped.
        assert_eq!(records.len(), 16);
        let buf = records
            .iter()
            .find(|r| r.record.team.as_str() == "BUF" && r.record.situation == Situation::All)
            .unwrap();
        assert_eq!(
            buf.game,
            GameSide {
                game_id: 2_024_020_001,
                game_type: GameType::Regular,
                date: NaiveDate::from_ymd_opt(2024, 10, 4).unwrap(),
                team: buf.record.team,
                opponent: TeamCode::parse("NJD").unwrap(),
                home: true,
            }
        );
        let s = &buf.record.stats;
        assert_eq!((s.games_played, s.toi_seconds), (1, 3600.0));
        assert_eq!((s.gf, s.ga, s.xgf, s.cf), (1.0, 4.0, 3.509, 73.0));
        let ott = records
            .iter()
            .find(|r| r.record.team.as_str() == "OTT")
            .unwrap();
        assert_eq!(ott.game.game_type, GameType::Playoffs);
        assert!(!ott.game.home);
        assert!(
            parse_team_games(TEAM_GAMES, Season::new(2023).unwrap())
                .unwrap()
                .iter()
                .all(|r| r.game.game_id == 2_023_020_010)
        );
    }

    #[test]
    fn reads_skater_game_lines() {
        let records = parse_skater_games(SKATER_GAMES).unwrap();
        assert_eq!(records.len(), 8);
        let line = records
            .iter()
            .find(|r| r.game.game_id == 2_024_020_036 && r.record.situation == Situation::All)
            .unwrap();
        assert_eq!(line.record.player.name, "Connor McDavid");
        assert_eq!(line.record.player.team.as_str(), "EDM");
        assert_eq!(line.game.opponent.as_str(), "CHI");
        assert_eq!(
            line.game.date,
            NaiveDate::from_ymd_opt(2024, 10, 12).unwrap()
        );
        let s = &line.record.stats;
        assert_eq!((s.games_played, s.toi_seconds), (1, 1412.0));
        assert_eq!(
            (s.goals, s.primary_assists, s.shots_on_goal),
            (0.0, 1.0, 3.0)
        );
        assert_eq!((s.gf, s.ga, s.ixg), (1.0, 1.0, 0.223));
    }

    #[test]
    fn rejects_unknown_venues_and_dates() {
        let bad_venue =
            SKATER_GAMES.replacen(",HOME,20241009,C,all,", ",NEUTRAL,20241009,C,all,", 1);
        let err = parse_skater_games(&bad_venue).unwrap_err();
        assert!(
            err.to_string().contains("home_or_away is `NEUTRAL`"),
            "{err}"
        );
        let bad_date = SKATER_GAMES.replacen(",20241009,C,all,", ",2024-10-09,C,all,", 1);
        let err = parse_skater_games(&bad_date).unwrap_err();
        assert!(err.to_string().contains("game date"), "{err}");
    }

    #[test]
    fn unzips_the_csv_from_a_download() {
        use std::io::Write as _;
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("README.txt", options).unwrap();
            zip.write_all(b"not this").unwrap();
            zip.start_file("2024.csv", options).unwrap();
            zip.write_all(SKATER_GAMES.as_bytes()).unwrap();
            zip.finish().unwrap();
        }
        assert_eq!(unzip_csv(buffer.get_ref()).unwrap(), SKATER_GAMES);
        let err = unzip_csv(b"not a zip").unwrap_err();
        assert!(err.to_string().contains("zip download"), "{err}");
    }
}
