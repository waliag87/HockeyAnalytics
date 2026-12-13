//! HTTP API for Iceplot.
//!
//! The API is read-only and stateless: every chart is described entirely by its query
//! string, so charts are shareable by URL and responses are cacheable. Data lives in
//! memory as a [`Dataset`](iceplot_core::Dataset) loaded from snapshot files and can be
//! swapped atomically when a background refresh completes.

#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod app;
pub mod dto;
pub mod error;
pub mod extract;
pub mod refresh;
pub mod routes;
pub mod store;

pub use app::{AppConfig, AppState, router};
pub use error::ApiError;
pub use store::Store;
