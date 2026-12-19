//! HTTP API for Iceplot.
//!
//! The data API is read-only and stateless: every chart is described entirely by its
//! query string, so charts are shareable by URL and responses are cacheable. Statistics
//! live in PostgreSQL (see `iceplot_db`) and are cached in memory by data version, so a
//! load by any process shows up everywhere within moments. See [`stats`].
//!
//! Accounts are the one stateful part: people sign in with Google and keep a list of
//! saved charts (each one a studio and its query string) in PostgreSQL. See [`accounts`],
//! [`google`] and [`session`].

#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod accounts;
pub mod app;
pub mod backfill;
pub mod dto;
pub mod error;
pub mod extract;
pub mod google;
pub mod refresh;
pub mod routes;
pub mod session;
pub mod stats;

pub use app::{AppConfig, AppState, router};
pub use error::ApiError;
pub use stats::Stats;
