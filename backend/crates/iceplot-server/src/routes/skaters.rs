use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use iceplot_core::query::{SkaterFilter, Sort, search_skaters, skater_card, skater_table};
use iceplot_core::{PlayerId, PositionFilter, SkaterMetric, TeamCode, TeamInfo};
use serde::Deserialize;

use super::{parse_metrics, resolve_season, resolve_situation, respond, validate_min_toi};
use crate::dto::{
    CardDto, CardsDto, MetricMap, SearchDto, SkaterRowDto, SkaterTableDto, TableMeta, round,
};
use crate::extract::ApiQuery;
use crate::{ApiError, AppState};

const MAX_ROWS: usize = 2_000;
const MAX_CARDS: usize = 4;
const MAX_SEARCH_RESULTS: usize = 20;

#[derive(Debug, Deserialize)]
pub struct TableParams {
    season: Option<String>,
    situation: Option<String>,
    metrics: String,
    position: Option<String>,
    /// Comma separated team codes.
    teams: Option<String>,
    min_toi: Option<f64>,
    sort: Option<String>,
    order: Option<String>,
    limit: Option<usize>,
}

fn parse_teams(raw: Option<&str>) -> Result<Vec<TeamCode>, ApiError> {
    raw.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| TeamCode::parse(t).map_err(ApiError::from))
        .collect()
}

fn parse_descending(raw: Option<&str>) -> Result<bool, ApiError> {
    match raw.map(str::trim) {
        None | Some("" | "desc") => Ok(true),
        Some("asc") => Ok(false),
        Some(other) => Err(ApiError::BadRequest(format!(
            "order must be `asc` or `desc`, not `{other}`."
        ))),
    }
}

/// League table of skaters with values and percentiles for the requested metrics.
pub async fn table(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiQuery(params): ApiQuery<TableParams>,
) -> Result<Response, ApiError> {
    let loaded = state.store.current();
    let snapshot = resolve_season(&loaded.dataset, params.season.as_deref())?;
    let situation = resolve_situation(snapshot, params.situation.as_deref())?;
    let metrics: Vec<SkaterMetric> = parse_metrics(&params.metrics)?;
    let filter = SkaterFilter {
        situation,
        position: params
            .position
            .as_deref()
            .unwrap_or_default()
            .parse::<PositionFilter>()?,
        teams: parse_teams(params.teams.as_deref())?,
        min_toi_minutes: validate_min_toi(params.min_toi)?,
    };
    let limit = params.limit.unwrap_or(MAX_ROWS);
    if !(1..=MAX_ROWS).contains(&limit) {
        return Err(ApiError::BadRequest(format!(
            "limit must be between 1 and {MAX_ROWS}."
        )));
    }

    let mut table = skater_table(snapshot, &filter, &metrics);
    if let Some(sort) = params.sort.as_deref().filter(|s| !s.is_empty()) {
        let metric: SkaterMetric = sort.parse()?;
        if !metrics.contains(&metric) {
            return Err(ApiError::BadRequest(format!(
                "sort metric `{metric}` must also be listed in metrics."
            )));
        }
        table.sort(Sort {
            metric,
            descending: parse_descending(params.order.as_deref())?,
        });
    }
    table.truncate(limit);

    let ids: Vec<&'static str> = metrics.iter().map(|m| m.id()).collect();
    let body = SkaterTableDto {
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
        min_toi: filter.min_toi_minutes,
        rows: table
            .rows
            .iter()
            .map(|row| SkaterRowDto {
                player: &row.subject.player,
                values: zip_rounded(&ids, &row.values, 4),
                percentiles: zip_rounded(&ids, &row.percentiles, 1),
            })
            .collect(),
    };
    Ok(respond(&headers, &loaded.etag, &body))
}

pub(crate) fn zip_rounded(
    ids: &[&'static str],
    values: &[Option<f64>],
    decimals: i32,
) -> MetricMap<Option<f64>> {
    ids.iter()
        .copied()
        .zip(values.iter().map(|v| v.map(|v| round(v, decimals))))
        .collect()
}

#[derive(Debug, Deserialize)]
pub struct CardParams {
    season: Option<String>,
    situation: Option<String>,
    /// Comma separated NHL player ids.
    ids: String,
    metrics: Option<String>,
    min_toi: Option<f64>,
}

/// Percentile cards for one to four skaters, each compared with their position group.
pub async fn cards(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiQuery(params): ApiQuery<CardParams>,
) -> Result<Response, ApiError> {
    let loaded = state.store.current();
    let snapshot = resolve_season(&loaded.dataset, params.season.as_deref())?;
    let situation = resolve_situation(snapshot, params.situation.as_deref())?;
    let metrics: Vec<SkaterMetric> =
        match params.metrics.as_deref().filter(|m| !m.trim().is_empty()) {
            Some(raw) => parse_metrics(raw)?,
            None => SkaterMetric::CARD_DEFAULT.to_vec(),
        };
    let min_toi = validate_min_toi(params.min_toi)?;
    let ids: Vec<PlayerId> = params
        .ids
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.parse()
                .map(PlayerId)
                .map_err(|_| ApiError::BadRequest(format!("`{s}` is not a player id.")))
        })
        .collect::<Result<_, _>>()?;
    if ids.is_empty() || ids.len() > MAX_CARDS {
        return Err(ApiError::BadRequest(format!(
            "Choose between 1 and {MAX_CARDS} players."
        )));
    }

    let cards = ids
        .iter()
        .map(|&id| {
            let card =
                skater_card(snapshot, id, situation, &metrics, min_toi).ok_or_else(|| {
                    ApiError::NotFound(format!(
                        "Player {id} has no {} record in {}.",
                        situation.label(),
                        snapshot.season
                    ))
                })?;
            let team = card.record.player.team;
            let team_name = snapshot
                .team(team)
                .map_or_else(|| TeamInfo::fallback(team).name, |t| t.info.name.clone());
            Ok(CardDto::new(&card, team_name))
        })
        .collect::<Result<Vec<_>, ApiError>>()?;

    let body = CardsDto {
        season: snapshot.season,
        season_label: snapshot.season.label(),
        situation,
        situation_label: situation.label(),
        min_toi,
        sources: snapshot.sources.clone(),
        cards,
    };
    Ok(respond(&headers, &loaded.etag, &body))
}

#[derive(Debug, Deserialize)]
pub struct SearchParams {
    season: Option<String>,
    q: String,
    limit: Option<usize>,
}

/// Name search for the player picker. Accent and case insensitive.
pub async fn search(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiQuery(params): ApiQuery<SearchParams>,
) -> Result<Response, ApiError> {
    let loaded = state.store.current();
    let snapshot = resolve_season(&loaded.dataset, params.season.as_deref())?;
    let query = params.q.trim();
    if query.chars().count() > 60 {
        return Err(ApiError::BadRequest(
            "Search text must be 60 characters or fewer.".into(),
        ));
    }
    let limit = params.limit.unwrap_or(8).clamp(1, MAX_SEARCH_RESULTS);
    let body = SearchDto {
        season: snapshot.season,
        results: search_skaters(snapshot, query, limit),
    };
    Ok(respond(&headers, &loaded.etag, &body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_team_lists_and_sort_order() {
        let teams = parse_teams(Some("tor, L.A,,")).unwrap();
        assert_eq!(
            teams.iter().map(TeamCode::as_str).collect::<Vec<_>>(),
            vec!["TOR", "LAK"]
        );
        assert!(parse_teams(Some("TORONTO")).is_err());
        assert!(parse_teams(None).unwrap().is_empty());
        assert!(parse_descending(None).unwrap());
        assert!(!parse_descending(Some("asc")).unwrap());
        assert!(parse_descending(Some("up")).is_err());
    }
}
