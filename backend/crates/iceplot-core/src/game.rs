//! Games: which part of the year they belong to, and spans of dates.

use std::fmt;
use std::str::FromStr;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::DomainError;

/// The part of the year a game belongs to. Statistics from the two are never mixed.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum GameType {
    #[default]
    Regular,
    Playoffs,
}

impl GameType {
    pub const ALL: [Self; 2] = [Self::Regular, Self::Playoffs];

    /// The stable identifier used in URLs, JSON and the database.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Regular => "regular",
            Self::Playoffs => "playoffs",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Regular => "regular season",
            Self::Playoffs => "playoffs",
        }
    }
}

impl FromStr for GameType {
    type Err = DomainError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "regular" | "r" | "02" => Ok(Self::Regular),
            "playoffs" | "playoff" | "p" | "03" => Ok(Self::Playoffs),
            _ => Err(DomainError::InvalidGameType(s.to_owned())),
        }
    }
}

impl fmt::Display for GameType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// An inclusive span of game dates, such as "since the trade deadline".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DateRange {
    from: NaiveDate,
    to: NaiveDate,
}

impl DateRange {
    pub fn new(from: NaiveDate, to: NaiveDate) -> Result<Self, DomainError> {
        if from <= to {
            Ok(Self { from, to })
        } else {
            Err(DomainError::InvalidDateRange(format!(
                "{from} is after {to}"
            )))
        }
    }

    pub const fn from(self) -> NaiveDate {
        self.from
    }

    pub const fn to(self) -> NaiveDate {
        self.to
    }

    pub fn contains(self, date: NaiveDate) -> bool {
        (self.from..=self.to).contains(&date)
    }
}

impl fmt::Display for DateRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} to {}", self.from, self.to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_types_round_trip_and_accept_nhl_codes() {
        for game_type in GameType::ALL {
            assert_eq!(game_type.id().parse::<GameType>().unwrap(), game_type);
            let json = serde_json::to_string(&game_type).unwrap();
            assert_eq!(json, format!("\"{}\"", game_type.id()));
        }
        assert_eq!("02".parse::<GameType>().unwrap(), GameType::Regular);
        assert_eq!("03".parse::<GameType>().unwrap(), GameType::Playoffs);
        assert!("preseason".parse::<GameType>().is_err());
    }

    #[test]
    fn date_ranges_are_ordered_and_inclusive() {
        let day = |d| NaiveDate::from_ymd_opt(2025, 1, d).unwrap();
        let range = DateRange::new(day(5), day(10)).unwrap();
        assert!(range.contains(day(5)) && range.contains(day(10)));
        assert!(!range.contains(day(11)));
        assert_eq!(range.to_string(), "2025-01-05 to 2025-01-10");
        assert!(DateRange::new(day(10), day(5)).is_err());
        assert!(DateRange::new(day(5), day(5)).is_ok());
    }
}
