use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::DomainError;

/// An NHL season, identified by the calendar year in which it starts.
///
/// `Season(2024)` is the 2024–25 season. The NHL's own APIs use an eight digit id
/// (`20242025`); both forms are accepted when parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct Season(u16);

impl Season {
    /// The first season with public expected-goals data from our sources.
    pub const EARLIEST: u16 = 2008;
    /// A generous upper bound that keeps obviously wrong input out.
    pub const LATEST: u16 = 2100;

    pub fn new(start_year: u16) -> Result<Self, DomainError> {
        if (Self::EARLIEST..=Self::LATEST).contains(&start_year) {
            Ok(Self(start_year))
        } else {
            Err(DomainError::InvalidSeason(start_year.to_string()))
        }
    }

    pub const fn start_year(self) -> u16 {
        self.0
    }

    /// The NHL's eight digit identifier, e.g. `20242025`.
    pub fn nhl_id(self) -> u32 {
        u32::from(self.0) * 10_000 + u32::from(self.0) + 1
    }

    /// The season under way, or about to start, on `date`. A season runs from
    /// September (training camps) to the following summer's last playoff game.
    pub fn containing(date: chrono::NaiveDate) -> Result<Self, DomainError> {
        use chrono::Datelike as _;
        let year = if date.month() >= 9 {
            date.year()
        } else {
            date.year() - 1
        };
        u16::try_from(year)
            .map_err(|_| DomainError::InvalidSeason(year.to_string()))
            .and_then(Self::new)
    }

    /// The season `n` seasons before this one, if it is not before the earliest.
    pub fn back(self, n: u16) -> Option<Self> {
        self.0.checked_sub(n).and_then(|year| Self::new(year).ok())
    }

    /// Human label using an en dash, e.g. `2024–25`.
    pub fn label(self) -> String {
        format!("{}–{:02}", self.0, (self.0 + 1) % 100)
    }
}

impl TryFrom<u16> for Season {
    type Error = DomainError;
    fn try_from(value: u16) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Season> for u16 {
    fn from(season: Season) -> Self {
        season.0
    }
}

impl FromStr for Season {
    type Err = DomainError;

    /// Accepts `2024`, `20242025`, `2024-25` and `2024–25`.
    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let invalid = || DomainError::InvalidSeason(raw.to_owned());
        let s = raw.trim();
        let digits: String = s.chars().filter(char::is_ascii_digit).collect();
        let consistent =
            |start: u16, end_suffix: u16, modulus: u16| (start + 1) % modulus == end_suffix;
        let start = match digits.len() {
            4 if digits.len() == s.len() => digits.parse::<u16>().map_err(|_| invalid())?,
            8 if digits.len() == s.len() => {
                let start: u16 = digits[..4].parse().map_err(|_| invalid())?;
                let end: u16 = digits[4..].parse().map_err(|_| invalid())?;
                if !consistent(start, end, 10_000) {
                    return Err(invalid());
                }
                start
            }
            6 => {
                let (head, tail) = s.split_once(['-', '–']).ok_or_else(invalid)?;
                let start: u16 = head.parse().map_err(|_| invalid())?;
                let end: u16 = tail.parse().map_err(|_| invalid())?;
                if tail.len() != 2 || !consistent(start, end, 100) {
                    return Err(invalid());
                }
                start
            }
            _ => return Err(invalid()),
        };
        Self::new(start).map_err(|_| invalid())
    }
}

impl fmt::Display for Season {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_season_a_date_falls_in() {
        let on = |y, m, d| Season::containing(chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap());
        assert_eq!(on(2026, 12, 19).unwrap().start_year(), 2026);
        assert_eq!(on(2027, 6, 20).unwrap().start_year(), 2026);
        assert_eq!(on(2027, 8, 31).unwrap().start_year(), 2026);
        assert_eq!(on(2027, 9, 1).unwrap().start_year(), 2027);
        assert!(on(2008, 8, 1).is_err());
    }

    #[test]
    fn counts_back_no_further_than_the_earliest_season() {
        let season = Season::new(2026).unwrap();
        assert_eq!(season.back(5).unwrap().start_year(), 2021);
        assert_eq!(season.back(0), Some(season));
        assert_eq!(Season::new(2010).unwrap().back(3), None);
    }

    #[test]
    fn parses_every_supported_spelling() {
        for raw in ["2024", "20242025", "2024-25", "2024–25", " 2024 "] {
            assert_eq!(raw.parse::<Season>().unwrap().start_year(), 2024, "{raw}");
        }
    }

    #[test]
    fn rejects_inconsistent_or_out_of_range_input() {
        for raw in [
            "",
            "24",
            "20242026",
            "2024-26",
            "1999",
            "abcd",
            "2024-2025x",
            "3000",
        ] {
            assert!(raw.parse::<Season>().is_err(), "{raw} should be rejected");
        }
    }

    #[test]
    fn formats_labels_and_ids() {
        let season = Season::new(2099).unwrap();
        assert_eq!(season.label(), "2099–00");
        assert_eq!(season.nhl_id(), 20_992_100);
        assert_eq!(Season::new(2024).unwrap().to_string(), "2024–25");
    }

    #[test]
    fn serde_round_trips_as_a_number() {
        let season = Season::new(2023).unwrap();
        let json = serde_json::to_string(&season).unwrap();
        assert_eq!(json, "2023");
        assert_eq!(serde_json::from_str::<Season>(&json).unwrap(), season);
        assert!(serde_json::from_str::<Season>("1900").is_err());
    }
}
