//! The signed-in account's saved charts.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

use crate::accounts::{NewChart, Saved, SavedChart};
use crate::extract::ApiJson;
use crate::session::SignedIn;
use crate::{ApiError, AppState};

#[derive(Debug, Serialize)]
pub struct ChartList {
    charts: Vec<SavedChart>,
}

pub async fn list(
    State(state): State<AppState>,
    session: SignedIn,
) -> Result<Json<ChartList>, ApiError> {
    let charts = state.auth.accounts.charts(&session.user).await?;
    Ok(Json(ChartList { charts }))
}

/// `201 Created` for a new chart; `200 OK` when the same settings were already saved
/// and the existing entry was renamed instead.
pub async fn save(
    State(state): State<AppState>,
    session: SignedIn,
    ApiJson(body): ApiJson<NewChart>,
) -> Result<Response, ApiError> {
    let (chart, outcome) = state.auth.accounts.save_chart(&session.user, body).await?;
    Ok(match outcome {
        Saved::Created => {
            let location = HeaderValue::from_str(&format!("/api/v1/charts/{}", chart.id))
                .unwrap_or_else(|_| HeaderValue::from_static("/api/v1/charts"));
            (
                StatusCode::CREATED,
                [(header::LOCATION, location)],
                Json(chart),
            )
                .into_response()
        }
        Saved::Updated => Json(chart).into_response(),
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rename {
    title: String,
}

fn chart_id(raw: &str) -> Result<i64, ApiError> {
    raw.parse()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| ApiError::NotFound("That chart was not found in your saved charts.".into()))
}

pub async fn rename(
    State(state): State<AppState>,
    session: SignedIn,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<Rename>,
) -> Result<Json<SavedChart>, ApiError> {
    let chart = state
        .auth
        .accounts
        .rename_chart(&session.user, chart_id(&id)?, &body.title)
        .await?;
    Ok(Json(chart))
}

pub async fn delete(
    State(state): State<AppState>,
    session: SignedIn,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    state
        .auth
        .accounts
        .delete_chart(&session.user, chart_id(&id)?)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
