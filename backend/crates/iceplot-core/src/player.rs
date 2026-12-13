use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::{DomainError, TeamCode};

/// The NHL's numeric player id. Every source we use keys players by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PlayerId(pub u32);

impl fmt::Display for PlayerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Position {
    #[serde(rename = "C")]
    Center,
    #[serde(rename = "L")]
    LeftWing,
    #[serde(rename = "R")]
    RightWing,
    #[serde(rename = "D")]
    Defense,
}

impl Position {
    pub const fn group(self) -> PositionGroup {
        match self {
            Self::Defense => PositionGroup::Defense,
            Self::Center | Self::LeftWing | Self::RightWing => PositionGroup::Forward,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::Center => "C",
            Self::LeftWing => "L",
            Self::RightWing => "R",
            Self::Defense => "D",
        }
    }
}

impl FromStr for Position {
    type Err = DomainError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        // Sources sometimes list several positions ("C, R"); the first is primary.
        let primary = s.split([',', '/']).next().unwrap_or_default().trim();
        match primary.to_ascii_uppercase().as_str() {
            "C" => Ok(Self::Center),
            "L" | "LW" => Ok(Self::LeftWing),
            "R" | "RW" => Ok(Self::RightWing),
            "D" => Ok(Self::Defense),
            _ => Err(DomainError::InvalidPosition(s.to_owned())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PositionGroup {
    Forward,
    Defense,
}

impl PositionGroup {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Forward => "forwards",
            Self::Defense => "defenders",
        }
    }
}

/// A position selector as used by filters in the API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PositionFilter {
    #[default]
    #[serde(rename = "all")]
    All,
    #[serde(rename = "F")]
    Forwards,
    #[serde(rename = "D")]
    Defense,
    #[serde(untagged)]
    Exact(Position),
}

impl PositionFilter {
    pub fn matches(self, position: Position) -> bool {
        match self {
            Self::All => true,
            Self::Forwards => position.group() == PositionGroup::Forward,
            Self::Defense => position.group() == PositionGroup::Defense,
            Self::Exact(p) => p == position,
        }
    }
}

impl FromStr for PositionFilter {
    type Err = DomainError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "" | "ALL" => Ok(Self::All),
            "F" => Ok(Self::Forwards),
            "D" => Ok(Self::Defense),
            other => other
                .parse::<Position>()
                .map(Self::Exact)
                .map_err(|_| DomainError::InvalidPositionFilter(s.to_owned())),
        }
    }
}

/// Identity of a skater as of a given season.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerInfo {
    pub id: PlayerId,
    pub name: String,
    /// The player's most recent team in the season.
    pub team: TeamCode,
    pub position: Position,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_positions_including_multi_position_strings() {
        assert_eq!("C, R".parse::<Position>().unwrap(), Position::Center);
        assert_eq!("rw".parse::<Position>().unwrap(), Position::RightWing);
        assert!("G".parse::<Position>().is_err());
    }

    #[test]
    fn position_filter_matches_groups_and_exact_positions() {
        let forwards: PositionFilter = "f".parse().unwrap();
        assert!(forwards.matches(Position::LeftWing));
        assert!(!forwards.matches(Position::Defense));
        let centers: PositionFilter = "C".parse().unwrap();
        assert!(centers.matches(Position::Center));
        assert!(!centers.matches(Position::RightWing));
        assert!(PositionFilter::All.matches(Position::Defense));
        assert!("X".parse::<PositionFilter>().is_err());
    }
}
