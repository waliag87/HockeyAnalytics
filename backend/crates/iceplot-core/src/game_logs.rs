//! Game logs: per-game counts from one source, ready to store.

use chrono::NaiveDate;

use crate::snapshot::TeamSeason;
use crate::{GameType, PlayerInfo, Season, Situation, SkaterStats, TeamCode, TeamStats};

/// How a game was decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Regulation,
    Overtime,
    Shootout,
}

impl Decision {
    /// The stable identifier used in the database.
    pub const fn id(self) -> &'static str {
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
