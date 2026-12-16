#![allow(clippy::unwrap_used)]
//! End-to-end tests of the HTTP API through the full router (middleware included).

#![allow(clippy::float_cmp)]

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use chrono::DateTime;
use http_body_util::BodyExt;
use iceplot_core::snapshot::{SNAPSHOT_FORMAT, TeamSeason};
use iceplot_core::{
    GameType, OffIce, PlayerId, PlayerInfo, Position, Season, SeasonSnapshot, Situation,
    SkaterRecord, SkaterStats, SourceAttribution, Standings, TeamCode, TeamInfo, TeamRecord,
    TeamStats,
};
use iceplot_db::testing::TestDb;
use iceplot_db::{Db, Game, GameLogs, SkaterGame};
use iceplot_server::accounts::{Accounts, AccountsConfig, HashCost};
use iceplot_server::session::{AuthState, CookiePolicy};
use iceplot_server::{AppConfig, AppState, Stats, router};
use pretty_assertions::assert_eq;
use serde_json::Value;
use tower::ServiceExt;

fn skater(
    id: u32,
    name: &str,
    team: &str,
    position: Position,
    situation: Situation,
    toi_min: f64,
    goals: f64,
) -> SkaterRecord {
    SkaterRecord {
        player: PlayerInfo {
            id: PlayerId(id),
            name: name.into(),
            team: TeamCode::parse(team).unwrap(),
            position,
        },
        situation,
        stats: SkaterStats {
            games_played: 40,
            toi_seconds: toi_min * 60.0,
            goals,
            // Whole numbers: the database stores counts as integers.
            primary_assists: (goals / 2.0).floor(),
            shots_on_goal: goals * 8.0,
            xgf: 20.0 + goals,
            xga: 30.0 - goals,
            cf: 400.0,
            ca: 380.0,
            off_ice: Some(OffIce {
                cf: 300.0,
                ca: 300.0,
                xgf: 20.0,
                xga: 20.0,
            }),
            ..SkaterStats::default()
        },
    }
}

fn season_snapshot(year: u16) -> SeasonSnapshot {
    let players = [
        (
            8_478_402,
            "Connor McDavid",
            "EDM",
            Position::Center,
            1000.0,
            20.0,
        ),
        (
            8_482_116,
            "Tim Stützle",
            "OTT",
            Position::Center,
            900.0,
            15.0,
        ),
        (
            8_478_483,
            "Mitch Marner",
            "TOR",
            Position::RightWing,
            950.0,
            12.0,
        ),
        (
            8_479_318,
            "Auston Matthews",
            "TOR",
            Position::Center,
            980.0,
            25.0,
        ),
        (
            8_480_069,
            "Cale Makar",
            "COL",
            Position::Defense,
            1200.0,
            10.0,
        ),
        (
            8_400_001,
            "Depth Winger",
            "OTT",
            Position::LeftWing,
            80.0,
            1.0,
        ),
    ];
    let mut skaters = Vec::new();
    for situation in [Situation::FiveOnFive, Situation::All] {
        for &(id, name, team, pos, toi, goals) in &players {
            skaters.push(skater(id, name, team, pos, situation, toi, goals));
        }
    }
    let team_stats = ["EDM", "TOR", "OTT", "COL"]
        .iter()
        .enumerate()
        .map(|(i, code)| TeamRecord {
            team: TeamCode::parse(code).unwrap(),
            situation: Situation::FiveOnFive,
            stats: TeamStats {
                games_played: 82,
                toi_seconds: 82.0 * 50.0 * 60.0,
                gf: 150.0 + 10.0 * i as f64,
                ga: 160.0,
                xgf: 160.0,
                xga: 150.0 + 5.0 * i as f64,
                ..TeamStats::default()
            },
        })
        .collect();
    let teams = ["EDM", "TOR", "OTT"]
        .iter()
        .map(|code| TeamSeason {
            info: TeamInfo::fallback(TeamCode::parse(code).unwrap()),
            standings: Some(Standings {
                games_played: 82,
                wins: 45,
                losses: 30,
                ot_losses: 7,
                points: 97,
            }),
        })
        .collect();
    SeasonSnapshot {
        format: SNAPSHOT_FORMAT,
        season: Season::new(year).unwrap(),
        generated_at: DateTime::from_timestamp(1_700_000_000 + i64::from(year), 0).unwrap(),
        sources: vec![SourceAttribution {
            name: "MoneyPuck.com".into(),
            url: "https://moneypuck.com/data.htm".into(),
        }],
        teams,
        skaters,
        team_stats,
    }
}

/// A router over a disposable database, which lives as long as this value.
struct Fixture {
    app: axum::Router,
    db: TestDb,
}

async fn app_with(snapshots: &[SeasonSnapshot], config: &AppConfig) -> Fixture {
    let test = TestDb::new().await;
    for snapshot in snapshots {
        test.db
            .write_season("moneypuck", GameType::Regular, snapshot)
            .await
            .unwrap();
    }
    let accounts = Accounts::open_in_memory(AccountsConfig {
        hash_cost: HashCost::INSECURE_FOR_TESTS,
        ..AccountsConfig::default()
    })
    .unwrap();
    let cookie = CookiePolicy {
        secure: true,
        max_age: std::time::Duration::from_secs(60),
    };
    let app = router(
        AppState {
            stats: Stats::new(test.db.clone()),
            auth: AuthState::new(accounts, cookie),
        },
        config,
    );
    Fixture { app, db: test }
}

async fn app() -> Fixture {
    app_with(
        &[season_snapshot(2023), season_snapshot(2024)],
        &AppConfig::default(),
    )
    .await
}

async fn send(
    app: axum::Router,
    uri: impl AsRef<str>,
    headers: &[(&str, &str)],
) -> (StatusCode, HeaderMap, Value) {
    let uri = uri.as_ref();
    let mut request = Request::builder().uri(uri);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = app
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, headers, json)
}

async fn get(uri: &str) -> (StatusCode, HeaderMap, Value) {
    let fixture = app().await;
    send(fixture.app.clone(), uri, &[]).await
}

async fn expect_problem(uri: &str, status: StatusCode, detail_fragment: &str) {
    let (got, headers, body) = get(uri).await;
    assert_eq!(got, status, "{uri}: {body}");
    assert_eq!(
        headers[header::CONTENT_TYPE],
        "application/problem+json",
        "{uri}"
    );
    assert_eq!(body["status"], status.as_u16());
    let detail = body["detail"].as_str().unwrap();
    assert!(
        detail.contains(detail_fragment),
        "{uri}: `{detail}` lacks `{detail_fragment}`"
    );
}

#[tokio::test]
async fn health_reports_loaded_seasons() {
    let (status, _, body) = get("/api/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["seasons"], 2);
}

#[tokio::test]
async fn catalog_describes_seasons_metrics_and_teams() {
    let (status, headers, body) = get("/api/v1/catalog").await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.contains_key(header::ETAG));
    assert!(
        headers[header::CACHE_CONTROL]
            .to_str()
            .unwrap()
            .contains("max-age")
    );
    let seasons: Vec<u64> = body["seasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_u64().unwrap())
        .collect();
    assert_eq!(seasons, vec![2024, 2023]);
    assert_eq!(body["seasons"][0]["label"], "2024–25");
    assert_eq!(
        body["seasons"][0]["situations"],
        serde_json::json!(["5v5", "all"])
    );
    assert_eq!(body["seasons"][0]["skaters"], 6);
    // A quarter of Makar's 1200 minutes.
    assert_eq!(body["seasons"][0]["suggested_min_toi"]["5v5"], 300.0);
    let xgf = body["metrics"]["skater"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "xga_per60")
        .unwrap();
    assert_eq!(xgf["polarity"], "lower_is_better");
    assert_eq!(xgf["unit"], "per60");
    assert_eq!(xgf["category_label"], "Expected goals");
    assert!(body["metrics"]["card_default"].as_array().unwrap().len() >= 6);
    // Every team with data, standings or not (COL has statistics only).
    let teams: Vec<&str> = body["teams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["code"].as_str().unwrap())
        .collect();
    assert_eq!(teams, ["COL", "EDM", "OTT", "TOR"]);
    assert_eq!(body["seasons"][0]["source"], "moneypuck");
    assert_eq!(
        body["seasons"][0]["available_sources"][0]["name"],
        "MoneyPuck.com"
    );
}

#[tokio::test]
async fn conditional_requests_get_304() {
    let (_, headers, _) = get("/api/v1/catalog").await;
    let etag = headers[header::ETAG].to_str().unwrap().to_owned();
    let fixture = app().await;
    let (status, headers, body) = send(
        fixture.app.clone(),
        "/api/v1/catalog",
        &[("if-none-match", &etag)],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert_eq!(headers[header::ETAG], etag.as_str());
    assert_eq!(body, Value::Null);
}

#[tokio::test]
async fn skater_table_filters_sorts_and_limits() {
    let (status, _, body) =
        get("/api/v1/skaters?season=2024&metrics=goals,xgf_pct&position=F&min_toi=100&sort=goals&order=desc&limit=3").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["season"], 2024);
    assert_eq!(body["situation"], "5v5");
    assert_eq!(body["population"], 4);
    assert_eq!(body["min_toi"], 100.0);
    let names: Vec<&str> = body["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["player"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        vec!["Auston Matthews", "Connor McDavid", "Tim Stützle"]
    );
    assert_eq!(body["rows"][0]["values"]["goals"], 25.0);
    assert_eq!(body["rows"][0]["percentiles"]["goals"], 87.5);
    assert_eq!(body["league"]["goals"]["median"], 17.5);
    assert_eq!(body["sources"][0]["name"], "MoneyPuck.com");
}

#[tokio::test]
async fn ascending_sort_and_default_season() {
    let (status, _, body) = get("/api/v1/skaters?metrics=goals&sort=goals&order=asc&limit=1").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["season"], 2024);
    assert_eq!(body["rows"][0]["player"]["name"], "Depth Winger");
}

#[tokio::test]
async fn team_filter_keeps_league_wide_percentiles() {
    let (_, _, all) = get("/api/v1/skaters?metrics=goals&position=F").await;
    let (_, _, toronto) = get("/api/v1/skaters?metrics=goals&position=F&teams=tor").await;
    assert_eq!(toronto["rows"].as_array().unwrap().len(), 2);
    assert_eq!(toronto["population"], all["population"]);
    let marner = |doc: &Value| {
        doc["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["player"]["name"] == "Mitch Marner")
            .unwrap()["percentiles"]["goals"]
            .clone()
    };
    assert_eq!(marner(&toronto), marner(&all));
}

#[tokio::test]
async fn skater_table_rejects_bad_input_with_problem_documents() {
    expect_problem(
        "/api/v1/skaters?metrics=nope",
        StatusCode::BAD_REQUEST,
        "unknown metric `nope`",
    )
    .await;
    expect_problem(
        "/api/v1/skaters?metrics=",
        StatusCode::BAD_REQUEST,
        "at least one metric",
    )
    .await;
    expect_problem("/api/v1/skaters", StatusCode::BAD_REQUEST, "metrics").await;
    expect_problem(
        "/api/v1/skaters?metrics=goals&sort=points",
        StatusCode::BAD_REQUEST,
        "must also be listed",
    )
    .await;
    expect_problem(
        "/api/v1/skaters?metrics=goals&limit=0",
        StatusCode::BAD_REQUEST,
        "limit",
    )
    .await;
    expect_problem(
        "/api/v1/skaters?metrics=goals&order=sideways&sort=goals",
        StatusCode::BAD_REQUEST,
        "order",
    )
    .await;
    expect_problem(
        "/api/v1/skaters?metrics=goals&min_toi=-5",
        StatusCode::BAD_REQUEST,
        "min_toi",
    )
    .await;
    expect_problem(
        "/api/v1/skaters?metrics=goals&min_toi=lots",
        StatusCode::BAD_REQUEST,
        "min_toi",
    )
    .await;
    expect_problem(
        "/api/v1/skaters?metrics=goals&position=G",
        StatusCode::BAD_REQUEST,
        "position",
    )
    .await;
    expect_problem(
        "/api/v1/skaters?metrics=goals&teams=TORONTO",
        StatusCode::BAD_REQUEST,
        "team code",
    )
    .await;
    expect_problem(
        "/api/v1/skaters?metrics=goals&season=1990",
        StatusCode::BAD_REQUEST,
        "invalid season",
    )
    .await;
    expect_problem(
        "/api/v1/skaters?metrics=goals&season=2015",
        StatusCode::NOT_FOUND,
        "Available: 2024–25, 2023–24",
    )
    .await;
    expect_problem(
        "/api/v1/skaters?metrics=goals&situation=5v4",
        StatusCode::NOT_FOUND,
        "5-on-4",
    )
    .await;
    let many = iceplot_core::SkaterMetric::ALL
        .iter()
        .take(17)
        .map(|m| m.id())
        .collect::<Vec<_>>()
        .join(",");
    expect_problem(
        &format!("/api/v1/skaters?metrics={many}"),
        StatusCode::BAD_REQUEST,
        "at most 16",
    )
    .await;
}

#[tokio::test]
async fn cards_compare_players_with_their_position_group() {
    let (status, _, body) =
        get("/api/v1/skaters/cards?ids=8478402,8480069&min_toi=100&metrics=goals,rel_xgf_pct")
            .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let cards = body["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[0]["player"]["name"], "Connor McDavid");
    assert_eq!(cards[0]["team_name"], "Edmonton Oilers");
    assert_eq!(cards[0]["peer_group"], "forward");
    assert_eq!(cards[0]["peers"], 4);
    assert_eq!(cards[0]["meets_minimum"], true);
    assert_eq!(cards[0]["metrics"][0]["id"], "goals");
    assert_eq!(cards[0]["metrics"][0]["percentile"], 62.5);
    assert_eq!(cards[1]["peer_group_label"], "defenders");
    assert_eq!(cards[1]["team_name"], "Colorado Avalanche");
}

#[tokio::test]
async fn cards_default_metrics_and_validation() {
    let (status, _, body) = get("/api/v1/skaters/cards?ids=8400001&min_toi=100").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["cards"][0]["meets_minimum"], false);
    assert_eq!(
        body["cards"][0]["metrics"].as_array().unwrap().len(),
        iceplot_core::SkaterMetric::CARD_DEFAULT.len()
    );
    expect_problem(
        "/api/v1/skaters/cards?ids=",
        StatusCode::BAD_REQUEST,
        "between 1 and 4",
    )
    .await;
    expect_problem(
        "/api/v1/skaters/cards?ids=1,2,3,4,5",
        StatusCode::BAD_REQUEST,
        "between 1 and 4",
    )
    .await;
    expect_problem(
        "/api/v1/skaters/cards?ids=abc",
        StatusCode::BAD_REQUEST,
        "not a player id",
    )
    .await;
    expect_problem(
        "/api/v1/skaters/cards?ids=42",
        StatusCode::NOT_FOUND,
        "Player 42",
    )
    .await;
}

#[tokio::test]
async fn search_is_accent_insensitive() {
    let (status, _, body) = get("/api/v1/skaters/search?q=stutzle").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["results"][0]["name"], "Tim Stützle");
    assert_eq!(body["results"].as_array().unwrap().len(), 1);
    let (_, _, toronto) = get("/api/v1/skaters/search?q=m&limit=2").await;
    assert_eq!(toronto["results"].as_array().unwrap().len(), 2);
    let long = "x".repeat(61);
    expect_problem(
        &format!("/api/v1/skaters/search?q={long}"),
        StatusCode::BAD_REQUEST,
        "60 characters",
    )
    .await;
}

#[tokio::test]
async fn team_table_includes_standings_and_fallback_names() {
    let (status, _, body) = get("/api/v1/teams?metrics=points,xga_per60,gsax").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let rows = body["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    let edm = rows.iter().find(|r| r["team"]["code"] == "EDM").unwrap();
    assert_eq!(edm["team"]["name"], "Edmonton Oilers");
    assert_eq!(edm["values"]["points"], 97.0);
    assert_eq!(edm["percentiles"]["xga_per60"], 87.5);
    // COL has no standings entry; it still appears with a directory name.
    let col = rows.iter().find(|r| r["team"]["code"] == "COL").unwrap();
    assert_eq!(col["team"]["name"], "Colorado Avalanche");
    assert_eq!(col["values"]["points"], Value::Null);
    expect_problem(
        "/api/v1/teams?metrics=goals_per60",
        StatusCode::BAD_REQUEST,
        "unknown metric",
    )
    .await;
}

#[tokio::test]
async fn empty_dataset_explains_how_to_load_data() {
    let fixture = app_with(&[], &AppConfig::default()).await;
    let app = fixture.app.clone();
    let (status, _, body) = send(app.clone(), "/api/v1/catalog", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["seasons"], serde_json::json!([]));
    let (status, _, body) = send(app, "/api/v1/skaters?metrics=goals", &[]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(body["detail"].as_str().unwrap().contains("iceplot ingest"));
}

#[tokio::test]
async fn unknown_api_paths_are_json_404s() {
    expect_problem("/api/v2/whatever", StatusCode::NOT_FOUND, "no API endpoint").await;
}

#[tokio::test]
async fn responses_carry_security_cors_and_request_id_headers() {
    let fixture = app().await;
    let (_, headers, _) = send(
        fixture.app.clone(),
        "/api/health",
        &[("origin", "https://example.com")],
    )
    .await;
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert!(
        headers["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("default-src 'self'")
    );
    assert_eq!(
        headers["referrer-policy"],
        "strict-origin-when-cross-origin"
    );
    assert_eq!(headers["access-control-allow-origin"], "*");
    assert!(!headers["x-request-id"].is_empty());
}

#[tokio::test]
async fn serves_the_front_end_with_spa_fallback_and_immutable_assets() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("index.html"),
        "<!doctype html><title>Iceplot</title>",
    )
    .unwrap();
    std::fs::create_dir(dir.path().join("assets")).unwrap();
    std::fs::write(dir.path().join("assets/app-abc123.js"), "console.log(1)").unwrap();
    let config = AppConfig {
        static_dir: Some(dir.path().to_owned()),
        ..AppConfig::default()
    };
    let fixture = app_with(&[season_snapshot(2024)], &config).await;
    let app = fixture.app.clone();

    let response = app
        .clone()
        .oneshot(
            Request::get("/studio/card?player=1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-cache");
    let html = response.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&html).contains("<title>Iceplot</title>"));

    let response = app
        .clone()
        .oneshot(
            Request::get("/assets/app-abc123.js")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        response.headers()[header::CACHE_CONTROL]
            .to_str()
            .unwrap()
            .contains("immutable")
    );

    // API routes still win over the SPA fallback, and keep their own cache policy.
    let response = app
        .oneshot(Request::get("/api/v1/catalog").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_ne!(response.headers()[header::CACHE_CONTROL], "no-cache");
}

/// MoneyPuck season totals for 2024, plus NST game logs for two EDM–TOR games.
async fn two_sources() -> Fixture {
    let fixture = app().await;
    let day = |d| chrono::NaiveDate::from_ymd_opt(2024, 10, d).unwrap();
    let line = |game_id, goals| SkaterGame {
        game_id,
        situation: Situation::FiveOnFive,
        player: PlayerInfo {
            id: PlayerId(8_478_402),
            name: "Connor McDavid".into(),
            team: TeamCode::parse("EDM").unwrap(),
            position: Position::Center,
        },
        stats: SkaterStats {
            games_played: 1,
            toi_seconds: 1200.0,
            goals,
            ..SkaterStats::default()
        },
    };
    let game = |id, date| Game {
        id,
        date,
        home: TeamCode::parse("EDM").unwrap(),
        away: TeamCode::parse("TOR").unwrap(),
        score: None,
        decided_in: None,
    };
    fixture
        .db
        .db
        .write_games(
            "nst",
            &GameLogs {
                season: Some(Season::new(2024).unwrap()),
                games: vec![game(1, day(8)), game(2, day(12))],
                skaters: vec![line(1, 2.0), line(2, 1.0)],
                ..GameLogs::default()
            },
        )
        .await
        .unwrap();
    fixture
}

fn goals(body: &Value) -> f64 {
    body["rows"][0]["values"]["goals"].as_f64().unwrap()
}

#[tokio::test]
async fn reads_any_source_and_splits_game_logs_by_date() {
    let fixture = two_sources().await;
    let call = |query: &str| {
        let uri = format!("/api/v1/skaters?season=2024&metrics=goals&sort=goals{query}");
        send(fixture.app.clone(), uri, &[])
    };

    // The best-ranked source by default; another by name.
    let (status, _, body) = call("").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["sources"][0]["name"], "MoneyPuck.com");
    let (_, _, body) = call("&source=nst").await;
    assert_eq!(body["sources"][0]["name"], "Natural Stat Trick");
    assert_eq!(goals(&body), 3.0);

    // A date range picks the source with game logs.
    let (status, _, body) = call("&from=2024-10-01&to=2024-10-10").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(goals(&body), 2.0);
    let (_, _, body) = call("&from=2024-10-10").await;
    assert_eq!(goals(&body), 1.0);

    let (_, _, catalog) = send(fixture.app.clone(), "/api/v1/catalog", &[]).await;
    let nst = &catalog["seasons"][0]["available_sources"][1];
    assert_eq!(nst["id"], "nst");
    assert_eq!(
        nst["game_dates"],
        serde_json::json!({ "from": "2024-10-08", "to": "2024-10-12" })
    );
}

#[tokio::test]
async fn explains_selections_that_cannot_be_met() {
    let fixture = two_sources().await;
    for (uri, status, fragment) in [
        (
            "/api/v1/skaters?metrics=goals&season=2024&source=moneypuck&from=2024-10-01",
            StatusCode::NOT_FOUND,
            "game-by-game",
        ),
        (
            "/api/v1/skaters?metrics=goals&season=2023&from=2024-10-01",
            StatusCode::NOT_FOUND,
            "game-by-game",
        ),
        (
            "/api/v1/skaters?metrics=goals&season=2024&source=elsewhere",
            StatusCode::NOT_FOUND,
            "Available: moneypuck, nst",
        ),
        (
            "/api/v1/skaters?metrics=goals&season=2024&from=10/01/2024",
            StatusCode::BAD_REQUEST,
            "YYYY-MM-DD",
        ),
        (
            "/api/v1/skaters?metrics=goals&season=2024&from=2024-10-12&to=2024-10-01",
            StatusCode::BAD_REQUEST,
            "",
        ),
        (
            "/api/v1/teams?metrics=gf&game_type=playoffs",
            StatusCode::NOT_FOUND,
            "playoffs",
        ),
        (
            "/api/v1/teams?metrics=gf&game_type=preseason",
            StatusCode::BAD_REQUEST,
            "",
        ),
    ] {
        let (got, _, body) = send(fixture.app.clone(), uri, &[]).await;
        assert_eq!(got, status, "{uri}: {body}");
        let detail = body["detail"].as_str().unwrap();
        assert!(detail.contains(fragment), "{uri}: `{detail}`");
    }
}

#[tokio::test]
async fn new_loads_show_up_with_a_new_etag() {
    let test = TestDb::new().await;
    test.db
        .write_season("moneypuck", GameType::Regular, &season_snapshot(2023))
        .await
        .unwrap();
    let accounts = Accounts::open_in_memory(AccountsConfig {
        hash_cost: HashCost::INSECURE_FOR_TESTS,
        ..AccountsConfig::default()
    })
    .unwrap();
    let stats = Stats::new(test.db.clone()).with_recheck(std::time::Duration::from_secs(3600));
    let app = router(
        AppState {
            stats: stats.clone(),
            auth: AuthState::new(
                accounts,
                CookiePolicy {
                    secure: true,
                    max_age: std::time::Duration::from_secs(60),
                },
            ),
        },
        &AppConfig::default(),
    );
    let (_, before, body) = send(app.clone(), "/api/v1/catalog", &[]).await;
    assert_eq!(body["seasons"].as_array().unwrap().len(), 1);

    test.db
        .write_season("moneypuck", GameType::Regular, &season_snapshot(2024))
        .await
        .unwrap();
    // Within the recheck interval the cached version still serves...
    let (_, same, _) = send(app.clone(), "/api/v1/catalog", &[]).await;
    assert_eq!(same[header::ETAG], before[header::ETAG]);
    // ...until it is invalidated (as the refresh loop does) or the interval passes.
    stats.invalidate();
    let (_, after, body) = send(app, "/api/v1/catalog", &[]).await;
    assert_ne!(after[header::ETAG], before[header::ETAG]);
    assert_eq!(body["seasons"][0]["id"], 2024);
}

#[tokio::test]
async fn health_fails_when_the_database_is_unreachable() {
    let accounts = Accounts::open_in_memory(AccountsConfig::default()).unwrap();
    let app = router(
        AppState {
            stats: Stats::new(Db::connect("postgres://nobody@127.0.0.1:1/none", 1).unwrap()),
            auth: AuthState::new(
                accounts,
                CookiePolicy {
                    secure: true,
                    max_age: std::time::Duration::from_secs(60),
                },
            ),
        },
        &AppConfig::default(),
    );
    let (status, _, body) = send(app, "/api/health", &[]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
}
