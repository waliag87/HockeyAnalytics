//! Polite scrapers for public hockey statistics.
//!
//! Each source module exposes *pure* parsers (`&str` in, domain records out) and URL
//! builders. Network access goes through the [`Fetch`] trait so parsers and the ingest
//! pipeline are testable without a network, and so the production client can enforce
//! rate limits, retries and caching in one place.
//!
//! Sources:
//!
//! * [`moneypuck`]: season summary CSVs (skaters and teams, every situation).
//! * [`nst`]: Natural Stat Trick HTML tables (individual and on-ice skater tables, team table).
//! * [`nhl`]: the NHL's public JSON API, for team names, divisions and standings.
//! * [`saved`]: Natural Stat Trick pages saved by a person, read in place of the site.

#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod error;
pub mod fetch;
pub mod games;
pub mod moneypuck;
pub mod nhl;
pub mod nst;
pub mod pipeline;
pub mod robots;
pub mod saved;
pub mod table;

pub use error::SourceError;
pub use fetch::{Fetch, FetchError, PoliteClient, PoliteClientConfig};
pub use pipeline::{SourceKind, ingest_season};
pub use saved::SavedPages;
