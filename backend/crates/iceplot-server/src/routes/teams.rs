use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use iceplot_core::query::team_table;
use iceplot_core::{TeamInfo, TeamMetric};
use serde::Deserialize;

use super::skaters::zip_rounded;
use super::{parse_metrics, resolve_season, resolve_situation, respond};
use crate::dto::{TableMeta, TeamRowDto, TeamTableDto};
use crate::extract::ApiQuery;
use crate::{ApiError, AppState};

#[derive(Debug, Deserialize)]
pub struct TableParams {
    season: Option<String>,
    situation: Option<String>,
    metrics: String,
}

/// Every team's values and league percentiles for the requested metrics.
pub async fn table(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiQuery(params): ApiQuery<TableParams>,
) -> Result<Response, ApiError> {
    let loaded = state.store.current();
    let snapshot = resolve_season(&loaded.dataset, params.season.as_deref())?;
    let situation = resolve_situation(snapshot, params.situation.as_deref())?;
    let metrics: Vec<TeamMetric> = parse_metrics(&params.metrics)?;
    let table = team_table(snapshot, situation, &metrics);
    let ids: Vec<&'static str> = metrics.iter().map(|m| m.id()).collect();

    // Rows borrow team info from the snapshot; teams without one get a fallback.
    let fallbacks: Vec<TeamInfo> = table
        .rows
        .iter()
        .filter(|r| snapshot.team(r.subject.team).is_none())
        .map(|r| TeamInfo::fallback(r.subject.team))
        .collect();
    let info = |code| {
        snapshot
            .team(code)
            .map(|t| &t.info)
            .or_else(|| fallbacks.iter().find(|f| f.code == code))
    };

    let body = TeamTableDto {
        meta: TableMeta {
            season: snapshot.season,
            season_label: snapshot.season.label(),
            situation,
            situation_label: situation.label(),
            metrics: ids.clone(),
            population: table.population,
            league: ids
                .iter()
                .copied()
                .zip(table.summaries.iter().map(|s| s.map(Into::into)))
                .collect(),
            sources: snapshot.sources.clone(),
        },
        rows: table
            .rows
            .iter()
            .filter_map(|row| {
                Some(TeamRowDto {
                    team: info(row.subject.team)?,
                    values: zip_rounded(&ids, &row.values, 4),
                    percentiles: zip_rounded(&ids, &row.percentiles, 1),
                })
            })
            .collect(),
    };
    Ok(respond(&headers, &loaded.etag, &body))
}
