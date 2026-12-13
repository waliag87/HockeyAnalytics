use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::DomainError;

/// The manpower state a stat line was recorded in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Situation {
    #[serde(rename = "all")]
    All,
    #[serde(rename = "5v5")]
    FiveOnFive,
    #[serde(rename = "5v4")]
    FiveOnFour,
    #[serde(rename = "4v5")]
    FourOnFive,
}

impl Situation {
    pub const ALL: [Self; 4] = [
        Self::FiveOnFive,
        Self::All,
        Self::FiveOnFour,
        Self::FourOnFive,
    ];

    /// The stable identifier used in URLs and JSON.
    pub const fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::FiveOnFive => "5v5",
            Self::FiveOnFour => "5v4",
            Self::FourOnFive => "4v5",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All situations",
            Self::FiveOnFive => "5-on-5",
            Self::FiveOnFour => "5-on-4 power play",
            Self::FourOnFive => "4-on-5 penalty kill",
        }
    }
}

impl FromStr for Situation {
    type Err = DomainError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "all" => Ok(Self::All),
            "5v5" | "5on5" | "ev" => Ok(Self::FiveOnFive),
            "5v4" | "5on4" | "pp" => Ok(Self::FiveOnFour),
            "4v5" | "4on5" | "pk" => Ok(Self::FourOnFive),
            _ => Err(DomainError::InvalidSituation(s.to_owned())),
        }
    }
}

impl fmt::Display for Situation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_through_from_str_and_serde() {
        for situation in Situation::ALL {
            assert_eq!(situation.id().parse::<Situation>().unwrap(), situation);
            let json = serde_json::to_string(&situation).unwrap();
            assert_eq!(json, format!("\"{}\"", situation.id()));
        }
    }

    #[test]
    fn accepts_source_spellings() {
        assert_eq!("5on5".parse::<Situation>().unwrap(), Situation::FiveOnFive);
        assert_eq!("PP".parse::<Situation>().unwrap(), Situation::FiveOnFour);
        assert!("3v3".parse::<Situation>().is_err());
    }
}
