use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::DomainError;

/// A three-letter NHL team abbreviation, normalized to the league's own codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TeamCode([u8; 3]);

impl TeamCode {
    /// Parses a code, translating the dotted spellings some sites use (`L.A`, `T.B` …).
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        let upper = raw.trim().to_ascii_uppercase();
        let canonical = match upper.as_str() {
            "L.A" | "LA" => "LAK",
            "N.J" | "NJ" => "NJD",
            "S.J" | "SJ" => "SJS",
            "T.B" | "TB" => "TBL",
            "PHX" => "ARI",
            other => other,
        };
        let bytes = canonical.as_bytes();
        match bytes {
            [a, b, c] if bytes.iter().all(u8::is_ascii_uppercase) => Ok(Self([*a, *b, *c])),
            _ => Err(DomainError::InvalidTeamCode(raw.to_owned())),
        }
    }

    pub fn as_str(&self) -> &str {
        // Invariant: constructed only from ASCII uppercase bytes.
        std::str::from_utf8(&self.0).unwrap_or("???")
    }

    /// Looks up a team's code from its full name, e.g. "Toronto Maple Leafs".
    pub fn from_full_name(name: &str) -> Option<Self> {
        let wanted = name.trim();
        DIRECTORY
            .iter()
            .find(|(_, full)| full.eq_ignore_ascii_case(wanted))
            .or_else(|| {
                ALIASES
                    .iter()
                    .find(|(_, alias)| alias.eq_ignore_ascii_case(wanted))
            })
            .and_then(|(code, _)| Self::parse(code).ok())
    }

    /// The franchise's name, when it is in the built-in directory.
    pub fn full_name(&self) -> Option<&'static str> {
        DIRECTORY
            .iter()
            .find(|(code, _)| *code == self.as_str())
            .map(|(_, name)| *name)
    }
}

impl FromStr for TeamCode {
    type Err = DomainError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl TryFrom<String> for TeamCode {
    type Error = DomainError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<TeamCode> for String {
    fn from(code: TeamCode) -> Self {
        code.as_str().to_owned()
    }
}

impl fmt::Display for TeamCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Descriptive information about a team in a season.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamInfo {
    pub code: TeamCode,
    pub name: String,
    pub conference: Option<String>,
    pub division: Option<String>,
}

impl TeamInfo {
    /// Info from the built-in directory, used when no richer source is available.
    pub fn fallback(code: TeamCode) -> Self {
        Self {
            code,
            name: code
                .full_name()
                .map_or_else(|| code.to_string(), str::to_owned),
            conference: None,
            division: None,
        }
    }
}

const DIRECTORY: &[(&str, &str)] = &[
    ("ANA", "Anaheim Ducks"),
    ("ARI", "Arizona Coyotes"),
    ("BOS", "Boston Bruins"),
    ("BUF", "Buffalo Sabres"),
    ("CAR", "Carolina Hurricanes"),
    ("CBJ", "Columbus Blue Jackets"),
    ("CGY", "Calgary Flames"),
    ("CHI", "Chicago Blackhawks"),
    ("COL", "Colorado Avalanche"),
    ("DAL", "Dallas Stars"),
    ("DET", "Detroit Red Wings"),
    ("EDM", "Edmonton Oilers"),
    ("FLA", "Florida Panthers"),
    ("LAK", "Los Angeles Kings"),
    ("MIN", "Minnesota Wild"),
    ("MTL", "Montréal Canadiens"),
    ("NJD", "New Jersey Devils"),
    ("NSH", "Nashville Predators"),
    ("NYI", "New York Islanders"),
    ("NYR", "New York Rangers"),
    ("OTT", "Ottawa Senators"),
    ("PHI", "Philadelphia Flyers"),
    ("PIT", "Pittsburgh Penguins"),
    ("SEA", "Seattle Kraken"),
    ("SJS", "San Jose Sharks"),
    ("STL", "St. Louis Blues"),
    ("TBL", "Tampa Bay Lightning"),
    ("TOR", "Toronto Maple Leafs"),
    ("UTA", "Utah Mammoth"),
    ("VAN", "Vancouver Canucks"),
    ("VGK", "Vegas Golden Knights"),
    ("WPG", "Winnipeg Jets"),
    ("WSH", "Washington Capitals"),
];

const ALIASES: &[(&str, &str)] = &[
    ("MTL", "Montreal Canadiens"),
    ("UTA", "Utah Hockey Club"),
    ("UTA", "Utah HC"),
    ("STL", "St Louis Blues"),
    ("ARI", "Phoenix Coyotes"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_dotted_codes() {
        assert_eq!(TeamCode::parse("l.a").unwrap().as_str(), "LAK");
        assert_eq!(TeamCode::parse("T.B").unwrap().as_str(), "TBL");
        assert_eq!(TeamCode::parse(" tor ").unwrap().as_str(), "TOR");
    }

    #[test]
    fn rejects_malformed_codes() {
        for raw in ["", "TO", "TORO", "T0R", "tör"] {
            assert!(TeamCode::parse(raw).is_err(), "{raw}");
        }
    }

    #[test]
    fn resolves_full_names_and_aliases() {
        assert_eq!(
            TeamCode::from_full_name("Toronto Maple Leafs")
                .unwrap()
                .as_str(),
            "TOR"
        );
        assert_eq!(
            TeamCode::from_full_name("montreal canadiens")
                .unwrap()
                .as_str(),
            "MTL"
        );
        assert_eq!(
            TeamCode::from_full_name("Utah Hockey Club")
                .unwrap()
                .as_str(),
            "UTA"
        );
        assert!(TeamCode::from_full_name("Hartford Whalers").is_none());
    }

    #[test]
    fn serializes_as_string() {
        let code = TeamCode::parse("EDM").unwrap();
        assert_eq!(serde_json::to_string(&code).unwrap(), "\"EDM\"");
        assert!(serde_json::from_str::<TeamCode>("\"EDMX\"").is_err());
    }
}
