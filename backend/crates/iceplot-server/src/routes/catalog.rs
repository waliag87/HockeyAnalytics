use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use iceplot_core::{GameType, Situation, SkaterMetric, TeamMetric};

use super::respond;
use crate::dto::{Catalog, Health, MetricCatalog, SeasonDto};
use crate::stats::{Selection, Stats};
use crate::{ApiError, AppState};

/// Liveness and readiness: `200` once the database answers, `503` otherwise.
pub async fn health(State(state): State<AppState>) -> Result<Response, ApiError> {
    state.stats.db().ping().await?;
    let view = state.stats.view().await?;
    Ok(Json(Health {
        status: "ok",
        seasons: view.seasons(GameType::Regular).len(),
        updated_at: view.version.updated_at,
        data_version: view.version.run,
    })
    .into_response())
}

/// Everything a client needs to build its controls: seasons, situations, metric
/// definitions and teams.
pub async fn catalog(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let view = state.stats.view().await?;
    // Newest first. Each season is described by its best-ranked source.
    let mut seasons = Vec::new();
    let mut teams = Vec::new();
    for season in view.seasons(GameType::Regular) {
        let year = season.start_year().to_string();
        let selection = Selection {
            season: Some(&year),
            ..Selection::default()
        };
        let snapshot = state
            .stats
            .snapshot(&view, &Stats::resolve(&view, selection)?)
            .await?;
        let available = view.sources_for(season, GameType::Regular);
        seasons.push(SeasonDto::new(&snapshot, &available, &view.sources));
        if teams.is_empty() {
            teams = snapshot.teams.iter().map(|t| t.info.clone()).collect();
        }
    }
    let body = Catalog {
        updated_at: view.version.updated_at,
        seasons,
        situations: Situation::ALL.into_iter().map(Into::into).collect(),
        metrics: MetricCatalog {
            skater: SkaterMetric::ALL.iter().map(|m| m.def().into()).collect(),
            team: TeamMetric::ALL.iter().map(|m| m.def().into()).collect(),
            card_default: SkaterMetric::CARD_DEFAULT.iter().map(|m| m.id()).collect(),
        },
        teams,
    };
    Ok(respond(&headers, &view.etag, &body))
}
