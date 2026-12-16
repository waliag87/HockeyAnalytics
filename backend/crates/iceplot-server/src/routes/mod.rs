//! Route handlers. Each handler validates its query, reads the statistics it names
//! (cached in memory by data version), and responds with a cacheable JSON document.

pub mod auth;
pub mod catalog;
pub mod charts;
pub mod skaters;
pub mod teams;

use axum::Json;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use iceplot_core::{SeasonSnapshot, Situation};
use serde::{Deserialize, Serialize};

use crate::ApiError;
use crate::stats::Selection;

/// Upper bound on metrics per request, keeping responses small and charts legible.
pub const MAX_METRICS: usize = 16;
/// Upper bound on an ice-time minimum, in minutes (more than a full season of play).
pub const MAX_MIN_TOI: f64 = 5_000.0;

const CACHE_CONTROL: &str = "public, max-age=300, stale-while-revalidate=86400";

/// Serializes `body` with an `ETag`, or answers `304 Not Modified` when the client
/// already holds this version.
pub(crate) fn respond<T: Serialize>(request_headers: &HeaderMap, etag: &str, body: &T) -> Response {
    let etag_value =
        HeaderValue::from_str(etag).unwrap_or_else(|_| HeaderValue::from_static("\"0\""));
    let fresh = request_headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(|tag| tag.trim().trim_start_matches("W/"))
        .any(|tag| tag == etag || tag == "*");
    let mut response = if fresh {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        Json(body).into_response()
    };
    let headers = response.headers_mut();
    headers.insert(header::ETAG, etag_value);
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(CACHE_CONTROL),
    );
    response
}

/// The query parameters that pick which statistics a data route reads. All are
/// optional: the newest regular season from the best-ranked source, by default.
#[derive(Debug, Default, Deserialize)]
pub struct DataQuery {
    /// Starting year or label, e.g. `2024` or `2024-25`.
    season: Option<String>,
    /// Source id, e.g. `moneypuck` or `nst`.
    source: Option<String>,
    /// `regular` or `playoffs`.
    game_type: Option<String>,
    /// First game date to include, `YYYY-MM-DD`. Needs a source with game logs.
    from: Option<String>,
    /// Last game date to include, `YYYY-MM-DD`.
    to: Option<String>,
}

impl DataQuery {
    pub(crate) fn selection(&self) -> Selection<'_> {
        Selection {
            season: self.season.as_deref(),
            source: self.source.as_deref(),
            game_type: self.game_type.as_deref(),
            from: self.from.as_deref(),
            to: self.to.as_deref(),
        }
    }
}

pub(crate) fn resolve_situation(
    snapshot: &SeasonSnapshot,
    raw: Option<&str>,
) -> Result<Situation, ApiError> {
    let situation = raw
        .filter(|r| !r.trim().is_empty())
        .map_or(Ok(Situation::FiveOnFive), str::parse)?;
    if snapshot.situations().contains(&situation) {
        Ok(situation)
    } else {
        Err(ApiError::NotFound(format!(
            "No {} data for {}.",
            situation.label(),
            snapshot.season
        )))
    }
}

pub(crate) fn parse_metrics<M>(raw: &str) -> Result<Vec<M>, ApiError>
where
    M: std::str::FromStr<Err = iceplot_core::DomainError> + PartialEq,
{
    let metrics: Vec<M> = iceplot_core::metrics::parse_list(raw)?;
    if metrics.is_empty() {
        return Err(ApiError::BadRequest("Choose at least one metric.".into()));
    }
    if metrics.len() > MAX_METRICS {
        return Err(ApiError::BadRequest(format!(
            "Choose at most {MAX_METRICS} metrics."
        )));
    }
    Ok(metrics)
}

pub(crate) fn validate_min_toi(raw: Option<f64>) -> Result<f64, ApiError> {
    match raw {
        None => Ok(0.0),
        Some(v) if v.is_finite() && (0.0..=MAX_MIN_TOI).contains(&v) => Ok(v),
        Some(_) => Err(ApiError::BadRequest(format!(
            "min_toi must be between 0 and {MAX_MIN_TOI} minutes."
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respond_honours_if_none_match_lists_and_weak_tags() {
        let etag = "\"abc\"";
        for header_value in ["\"abc\"", "\"x\", \"abc\"", "W/\"abc\"", "*"] {
            let mut headers = HeaderMap::new();
            headers.insert(
                header::IF_NONE_MATCH,
                HeaderValue::from_str(header_value).unwrap(),
            );
            assert_eq!(
                respond(&headers, etag, &1).status(),
                StatusCode::NOT_MODIFIED,
                "{header_value}"
            );
        }
        let mut stale = HeaderMap::new();
        stale.insert(header::IF_NONE_MATCH, HeaderValue::from_static("\"old\""));
        let response = respond(&stale, etag, &1);
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::ETAG], etag);
    }

    #[test]
    fn min_toi_is_bounded() {
        assert_eq!(validate_min_toi(None).unwrap(), 0.0);
        assert_eq!(validate_min_toi(Some(200.0)).unwrap(), 200.0);
        assert!(validate_min_toi(Some(-1.0)).is_err());
        assert!(validate_min_toi(Some(f64::NAN)).is_err());
        assert!(validate_min_toi(Some(1e9)).is_err());
    }
}
