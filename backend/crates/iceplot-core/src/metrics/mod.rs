//! The metric catalog.
//!
//! Each metric is an enum variant with a stable string id, human-facing metadata and a
//! pure `compute` function. Adding a metric is a compile-checked change: the `match`
//! statements below are exhaustive.

mod skater;
mod team;

use serde::Serialize;

pub use skater::SkaterMetric;
pub use team::{TeamInputs, TeamMetric};

/// How a metric's value is expressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// A raw season total.
    Count,
    /// A rate per 60 minutes of ice time.
    Per60,
    /// A percentage on a 0–100 scale.
    Percent,
    /// Minutes of ice time.
    Minutes,
}

/// Which direction is "good". Drives percentile orientation and chart colouring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Polarity {
    HigherIsBetter,
    LowerIsBetter,
    /// Context, not quality (ice time, PDO, zone starts).
    Neutral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Usage,
    Scoring,
    Shooting,
    ShotShare,
    ExpectedGoals,
    Defense,
    Physical,
    Results,
    Goaltending,
}

impl Category {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Usage => "Usage",
            Self::Scoring => "Scoring",
            Self::Shooting => "Shooting",
            Self::ShotShare => "Shot share",
            Self::ExpectedGoals => "Expected goals",
            Self::Defense => "Defence",
            Self::Physical => "Puck battles",
            Self::Results => "Results",
            Self::Goaltending => "Goaltending",
        }
    }
}

/// Static, serializable description of a metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MetricDef {
    pub id: &'static str,
    pub label: &'static str,
    pub short_label: &'static str,
    pub description: &'static str,
    pub category: Category,
    pub unit: Unit,
    pub polarity: Polarity,
    /// Number of decimals that is meaningful when displaying the value.
    pub precision: u8,
}

pub(crate) fn per60(value: f64, toi_seconds: f64) -> Option<f64> {
    (toi_seconds > 0.0).then(|| value * 3600.0 / toi_seconds)
}

/// `part / (part + other) * 100`, or `None` when both are zero.
pub(crate) fn share(part: f64, other: f64) -> Option<f64> {
    let total = part + other;
    (total > 0.0).then(|| part / total * 100.0)
}

pub(crate) fn ratio_pct(numerator: f64, denominator: f64) -> Option<f64> {
    (denominator > 0.0).then(|| numerator / denominator * 100.0)
}

/// Generates a metric enum with `ALL`, `id()`, `FromStr` and string serde.
macro_rules! metric_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $id:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub const fn id(self) -> &'static str {
                match self { $(Self::$variant => $id),+ }
            }
        }

        impl ::std::str::FromStr for $name {
            type Err = $crate::DomainError;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s.trim() {
                    $($id => Ok(Self::$variant),)+
                    other => Err($crate::DomainError::UnknownMetric(other.to_owned())),
                }
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.id())
            }
        }

        impl ::serde::Serialize for $name {
            fn serialize<S: ::serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.id())
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D: ::serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let raw = <::std::borrow::Cow<'de, str>>::deserialize(deserializer)?;
                raw.parse().map_err(::serde::de::Error::custom)
            }
        }
    };
}
pub(crate) use metric_enum;

/// Parses a comma separated list of metric ids, rejecting duplicates.
pub fn parse_list<M>(raw: &str) -> Result<Vec<M>, crate::DomainError>
where
    M: std::str::FromStr<Err = crate::DomainError> + PartialEq,
{
    let mut out: Vec<M> = Vec::new();
    for part in raw.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let metric = part.parse::<M>()?;
        if !out.contains(&metric) {
            out.push(metric);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_guard_against_division_by_zero() {
        assert_eq!(per60(10.0, 0.0), None);
        assert_eq!(per60(1.0, 3600.0), Some(1.0));
        assert_eq!(share(0.0, 0.0), None);
        assert_eq!(share(3.0, 1.0), Some(75.0));
        assert_eq!(ratio_pct(1.0, 0.0), None);
        assert_eq!(ratio_pct(1.0, 4.0), Some(25.0));
    }

    #[test]
    fn parse_list_dedupes_and_reports_unknown_ids() {
        let parsed: Vec<SkaterMetric> = parse_list("xgf_pct, xgf_pct ,goals,").unwrap();
        assert_eq!(parsed, vec![SkaterMetric::XgfPct, SkaterMetric::Goals]);
        let err = parse_list::<SkaterMetric>("goals,nope").unwrap_err();
        assert_eq!(err, crate::DomainError::UnknownMetric("nope".into()));
    }

    #[test]
    fn metric_ids_are_unique_and_snake_case() {
        let mut ids: Vec<&str> = SkaterMetric::ALL.iter().map(|m| m.id()).collect();
        ids.extend(TeamMetric::ALL.iter().map(|m| m.id()));
        for id in &ids {
            assert!(
                id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
                "{id}"
            );
        }
        let skater: std::collections::HashSet<_> =
            SkaterMetric::ALL.iter().map(|m| m.id()).collect();
        assert_eq!(skater.len(), SkaterMetric::ALL.len());
        let team: std::collections::HashSet<_> = TeamMetric::ALL.iter().map(|m| m.id()).collect();
        assert_eq!(team.len(), TeamMetric::ALL.len());
    }

    #[test]
    fn definitions_match_their_ids_and_have_copy() {
        for metric in SkaterMetric::ALL {
            let def = metric.def();
            assert_eq!(def.id, metric.id());
            assert!(!def.label.is_empty() && !def.description.is_empty());
            assert!(
                def.short_label.len() <= 12,
                "short label too long: {}",
                def.short_label
            );
        }
        for metric in TeamMetric::ALL {
            let def = metric.def();
            assert_eq!(def.id, metric.id());
            assert!(!def.label.is_empty() && !def.description.is_empty());
            assert!(
                def.short_label.len() <= 12,
                "short label too long: {}",
                def.short_label
            );
        }
    }
}
