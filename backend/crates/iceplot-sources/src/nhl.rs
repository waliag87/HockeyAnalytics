//! The NHL's public web API (`api-web.nhle.com`): team names, divisions and standings.

use chrono::NaiveDate;
use iceplot_core::game_logs::Decision;
use iceplot_core::{
    GameType, PlayerId, Season, SourceAttribution, Standings, TeamCode, TeamInfo,
    snapshot::TeamSeason,
};
use serde::Deserialize;
use url::Url;

use crate::SourceError;

pub const NAME: &str = "NHL";
const BASE: &str = "https://api-web.nhle.com/v1/";

pub fn attribution() -> SourceAttribution {
    SourceAttribution {
        name: "NHL.com".into(),
        url: "https://www.nhl.com/standings".into(),
    }
}

fn url(path: &str) -> Url {
    Url::parse(BASE)
        .and_then(|b| b.join(path))
        .unwrap_or_else(|_| unreachable!("constant NHL URL is valid"))
}

pub fn seasons_url() -> Url {
    url("standings-season")
}

/// Per-team season statistics; we use it for correctly accented player names.
pub fn club_stats_url(team: TeamCode, season: Season) -> Url {
    url(&format!("club-stats/{team}/{}/2", season.nhl_id()))
}

pub fn standings_url(date: NaiveDate) -> Url {
    url(&format!("standings/{}", date.format("%Y-%m-%d")))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SeasonsResponse {
    seasons: Vec<SeasonEntry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SeasonEntry {
    id: u32,
    standings_end: NaiveDate,
}

/// The last date with standings for `season` (the regular-season finale, or the most
/// recent day for a season in progress).
pub fn parse_standings_end(json: &str, season: Season) -> Result<Option<NaiveDate>, SourceError> {
    let parsed: SeasonsResponse = serde_json::from_str(json)
        .map_err(|e| SourceError::format(NAME, format!("standings-season: {e}")))?;
    Ok(parsed
        .seasons
        .into_iter()
        .find(|s| s.id == season.nhl_id())
        .map(|s| s.standings_end))
}

#[derive(Deserialize)]
struct Localized {
    default: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StandingsResponse {
    standings: Vec<StandingRow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StandingRow {
    team_abbrev: Localized,
    team_name: Localized,
    conference_name: Option<String>,
    division_name: Option<String>,
    games_played: u32,
    wins: u32,
    losses: u32,
    ot_losses: u32,
    points: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClubStatsResponse {
    skaters: Vec<ClubSkater>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClubSkater {
    player_id: u32,
    first_name: Localized,
    last_name: Localized,
}

/// Full names, with their original diacritics, of every skater who played for a club.
pub fn parse_club_names(json: &str) -> Result<Vec<(PlayerId, String)>, SourceError> {
    let parsed: ClubStatsResponse = serde_json::from_str(json)
        .map_err(|e| SourceError::format(NAME, format!("club-stats: {e}")))?;
    Ok(parsed
        .skaters
        .into_iter()
        .map(|s| {
            (
                PlayerId(s.player_id),
                format!("{} {}", s.first_name.default, s.last_name.default),
            )
        })
        .collect())
}

pub fn parse_standings(json: &str) -> Result<Vec<TeamSeason>, SourceError> {
    let parsed: StandingsResponse = serde_json::from_str(json)
        .map_err(|e| SourceError::format(NAME, format!("standings: {e}")))?;
    parsed
        .standings
        .into_iter()
        .map(|row| {
            let code = TeamCode::parse(&row.team_abbrev.default)
                .map_err(|e| SourceError::format(NAME, e.to_string()))?;
            Ok(TeamSeason {
                info: TeamInfo {
                    code,
                    name: row.team_name.default,
                    conference: row.conference_name,
                    division: row.division_name,
                },
                standings: Some(Standings {
                    games_played: row.games_played,
                    wins: row.wins,
                    losses: row.losses,
                    ot_losses: row.ot_losses,
                    points: row.points,
                }),
            })
        })
        .collect()
}

/// One club's games in a season: preseason, regular season and playoffs.
pub fn club_schedule_url(team: TeamCode, season: Season) -> Url {
    url(&format!("club-schedule-season/{team}/{}", season.nhl_id()))
}

/// A game on the schedule, with its result once final.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledGame {
    pub id: u32,
    pub game_type: GameType,
    pub date: NaiveDate,
    pub home: TeamCode,
    pub away: TeamCode,
    /// Home and away goals, shootout winner included, once the game is final.
    pub score: Option<(u16, u16)>,
    pub decided_in: Option<Decision>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScheduleResponse {
    games: Vec<ScheduleGame>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScheduleGame {
    id: u32,
    game_type: u8,
    game_date: NaiveDate,
    game_state: String,
    home_team: ScheduleTeam,
    away_team: ScheduleTeam,
    game_outcome: Option<GameOutcome>,
}

#[derive(Deserialize)]
struct ScheduleTeam {
    abbrev: String,
    score: Option<u16>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameOutcome {
    last_period_type: String,
}

/// Regular-season and playoff games from a club schedule; preseason games are left
/// out. Results are kept only for games the NHL marks final.
pub fn parse_club_schedule(json: &str) -> Result<Vec<ScheduledGame>, SourceError> {
    let parsed: ScheduleResponse = serde_json::from_str(json)
        .map_err(|e| SourceError::format(NAME, format!("club-schedule-season: {e}")))?;
    let team = |abbrev: &str| {
        TeamCode::parse(abbrev).map_err(|e| SourceError::format(NAME, e.to_string()))
    };
    let mut games = Vec::with_capacity(parsed.games.len());
    for game in parsed.games {
        let game_type = match game.game_type {
            2 => GameType::Regular,
            3 => GameType::Playoffs,
            _ => continue,
        };
        let is_final = matches!(game.game_state.as_str(), "OFF" | "FINAL");
        let score = match (is_final, game.home_team.score, game.away_team.score) {
            (true, Some(home), Some(away)) => Some((home, away)),
            _ => None,
        };
        let decided_in = game.game_outcome.filter(|_| is_final).and_then(|o| {
            match o.last_period_type.as_str() {
                "REG" => Some(Decision::Regulation),
                "OT" => Some(Decision::Overtime),
                "SO" => Some(Decision::Shootout),
                _ => None,
            }
        });
        games.push(ScheduledGame {
            id: game.id,
            game_type,
            date: game.game_date,
            home: team(&game.home_team.abbrev)?,
            away: team(&game.away_team.abbrev)?,
            score,
            decided_in,
        });
    }
    Ok(games)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEASONS: &str = include_str!("../tests/fixtures/nhl_standings_season.json");
    const STANDINGS: &str = include_str!("../tests/fixtures/nhl_standings_2025-04-17.json");

    #[test]
    fn finds_the_end_of_a_season() {
        let end = parse_standings_end(SEASONS, Season::new(2024).unwrap()).unwrap();
        assert_eq!(end, NaiveDate::from_ymd_opt(2025, 4, 17));
        assert_eq!(
            parse_standings_end(SEASONS, Season::new(2010).unwrap()).unwrap(),
            None
        );
        assert!(parse_standings_end("{}", Season::new(2010).unwrap()).is_err());
    }

    #[test]
    fn parses_real_standings() {
        let teams = parse_standings(STANDINGS).unwrap();
        let tor = teams
            .iter()
            .find(|t| t.info.code.as_str() == "TOR")
            .unwrap();
        assert_eq!(tor.info.name, "Toronto Maple Leafs");
        assert_eq!(tor.info.division.as_deref(), Some("Atlantic"));
        assert_eq!(tor.info.conference.as_deref(), Some("Eastern"));
        let st = tor.standings.unwrap();
        assert_eq!(
            (st.games_played, st.wins, st.losses, st.ot_losses, st.points),
            (82, 52, 26, 4, 108)
        );
    }

    #[test]
    fn parses_accented_names_from_club_stats() {
        let names = parse_club_names(include_str!(
            "../tests/fixtures/nhl_club_stats_OTT_20242025.json"
        ))
        .unwrap();
        assert!(
            names.contains(&(PlayerId(8_482_116), "Tim Stützle".to_owned())),
            "{names:?}"
        );
        assert!(parse_club_names("[]").is_err());
    }

    #[test]
    fn builds_urls() {
        let ott = TeamCode::parse("OTT").unwrap();
        assert_eq!(
            club_stats_url(ott, Season::new(2024).unwrap()).as_str(),
            "https://api-web.nhle.com/v1/club-stats/OTT/20242025/2"
        );
        let date = NaiveDate::from_ymd_opt(2025, 4, 17).unwrap();
        assert_eq!(
            standings_url(date).as_str(),
            "https://api-web.nhle.com/v1/standings/2025-04-17"
        );
        assert_eq!(
            seasons_url().as_str(),
            "https://api-web.nhle.com/v1/standings-season"
        );
    }

    const SCHEDULE: &str = include_str!("../tests/fixtures/nhl_club_schedule_EDM_20242025.json");

    #[test]
    fn reads_results_and_how_games_ended_from_a_club_schedule() {
        let edm = TeamCode::parse("EDM").unwrap();
        assert_eq!(
            club_schedule_url(edm, Season::new(2024).unwrap()).as_str(),
            "https://api-web.nhle.com/v1/club-schedule-season/EDM/20242025"
        );
        let games = parse_club_schedule(SCHEDULE).unwrap();
        // The preseason game is left out.
        let ids: Vec<u32> = games.iter().map(|g| g.id).collect();
        assert_eq!(
            ids,
            [
                2_024_020_008,
                2_024_020_056,
                2_024_020_819,
                2_024_030_181,
                2_024_029_999
            ]
        );
        let first = &games[0];
        assert_eq!(first.game_type, GameType::Regular);
        assert_eq!(first.date, NaiveDate::from_ymd_opt(2024, 10, 9).unwrap());
        assert_eq!((first.home, first.away.as_str()), (edm, "WPG"));
        assert_eq!(
            (first.score, first.decided_in),
            (Some((0, 6)), Some(Decision::Regulation))
        );
        assert_eq!(games[1].decided_in, Some(Decision::Overtime));
        assert_eq!(
            (games[2].score, games[2].decided_in),
            (Some((2, 3)), Some(Decision::Shootout))
        );
        assert_eq!(games[3].game_type, GameType::Playoffs);
        assert_eq!(games[3].home.as_str(), "LAK");
        // A game not yet played has no result.
        assert_eq!((games[4].score, games[4].decided_in), (None, None));
    }

    #[test]
    fn reports_a_malformed_schedule() {
        let err = parse_club_schedule("{\"games\": 3}").unwrap_err();
        assert!(err.to_string().contains("club-schedule-season"), "{err}");
    }
}
