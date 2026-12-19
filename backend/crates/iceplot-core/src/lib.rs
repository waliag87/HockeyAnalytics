//! Domain model and analytics for Iceplot.
//!
//! This crate is deliberately free of I/O. It defines:
//!
//! * the vocabulary of the domain ([`Season`], [`Situation`], [`Position`], [`TeamCode`] …),
//! * normalized per-season statistics ([`SkaterStats`], [`TeamStats`]) that every data
//!   source is mapped into,
//! * a typed metric catalog ([`SkaterMetric`], [`TeamMetric`]) describing how each derived
//!   number is computed and how it should be read,
//! * the analytics used by the API: filtering, percentile ranks, league summaries and
//!   player cards ([`query`]).

#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod analytics;
pub mod error;
pub mod game;
pub mod game_logs;
pub mod metrics;
pub mod player;
pub mod query;
pub mod season;
pub mod situation;
pub mod snapshot;
pub mod stats;
pub mod team;

pub use error::DomainError;
pub use game::{DateRange, GameType};
pub use metrics::{Category, MetricDef, Polarity, SkaterMetric, TeamMetric, Unit};
pub use player::{PlayerId, PlayerInfo, Position, PositionFilter, PositionGroup};
pub use season::Season;
pub use situation::Situation;
pub use snapshot::{Dataset, SeasonSnapshot, SkaterRecord, SourceAttribution, TeamRecord};
pub use stats::{OffIce, SkaterStats, Standings, TeamStats};
pub use team::{TeamCode, TeamInfo};
