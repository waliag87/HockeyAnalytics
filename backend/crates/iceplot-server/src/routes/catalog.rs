use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use iceplot_core::{Situation, SkaterMetric, TeamMetric};

use super::respond;
use crate::AppState;
use crate::dto::{Catalog, Health, MetricCatalog, SeasonDto};

pub async fn health(State(state): State<AppState>) -> axum::Json<Health> {
    let loaded = state.store.current();
    axum::Json(Health {
        status: "ok",
        seasons: loaded.dataset.seasons().count(),
        updated_at: loaded.dataset.updated_at(),
    })
}

/// Everything a client needs to build its controls: seasons, situations, metric
/// definitions and teams.
pub async fn catalog(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let loaded = state.store.current();
    let dataset = &loaded.dataset;
    let body = Catalog {
        updated_at: dataset.updated_at(),
        seasons: dataset.seasons().map(SeasonDto::from).collect(),
        situations: Situation::ALL.into_iter().map(Into::into).collect(),
        metrics: MetricCatalog {
            skater: SkaterMetric::ALL.iter().map(|m| m.def().into()).collect(),
            team: TeamMetric::ALL.iter().map(|m| m.def().into()).collect(),
            card_default: SkaterMetric::CARD_DEFAULT.iter().map(|m| m.id()).collect(),
        },
        teams: dataset
            .latest()
            .map(|s| s.teams.iter().map(|t| t.info.clone()).collect())
            .unwrap_or_default(),
    };
    respond(&headers, &loaded.etag, &body)
}
