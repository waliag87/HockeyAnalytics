//! HTTP API for Iceplot.
//!
//! The data API is read-only and stateless: every chart is described entirely by its
//! query string, so charts are shareable by URL and responses are cacheable. Data lives
//! in memory as a [`Dataset`](iceplot_core::Dataset) loaded from snapshot files and can
//! be swapped atomically when a background refresh completes.
//!
//! Accounts are the one stateful part: people sign in with Google and keep a list of
//! saved charts (each one a studio and its query string) in SQLite. See [`accounts`],
//! [`google`] and [`session`].

#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod accounts;
pub mod app;
pub mod dto;
pub mod error;
pub mod extract;
pub mod google;
pub mod refresh;
pub mod routes;
pub mod session;
pub mod store;

pub use app::{AppConfig, AppState, router};
pub use error::ApiError;
pub use store::Store;
