//! The backfill against a real database, with the sites replaced by canned pages.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::io::Write as _;
use std::sync::Mutex;

use iceplot_core::{GameType, Season, TeamCode};
use iceplot_db::testing::TestDb;
use iceplot_db::{Grain, JobStatus, SnapshotKey};
use iceplot_server::backfill::{self, Plan, StatusTable};
use iceplot_sources::{Fetch, FetchError, SourceKind, moneypuck, nhl};
use url::Url;

const TEAM_GAMES: &str =
    include_str!("../../iceplot-sources/tests/fixtures/moneypuck_team_games.csv");
const SKATER_GAMES: &str =
    include_str!("../../iceplot-sources/tests/fixtures/moneypuck_skater_games.csv");

/// Canned pages by URL; anything else answers 404. Pages can be added between runs.
#[derive(Default)]
struct Pages {
    bodies: Mutex<HashMap<String, Vec<u8>>>,
    asked: Mutex<Vec<String>>,
}

impl Pages {
    fn put(&self, url: &Url, body: impl Into<Vec<u8>>) {
        self.bodies
            .lock()
            .unwrap()
            .insert(url.to_string(), body.into());
    }

    fn asked_for(&self, needle: &str) -> usize {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|u| u.contains(needle))
            .count()
    }
}

impl Fetch for Pages {
    async fn fetch_text(&self, url: &Url) -> Result<String, FetchError> {
        Ok(String::from_utf8(self.fetch_bytes(url).await?).unwrap())
    }

    fn fetch_bytes(&self, url: &Url) -> impl Future<Output = Result<Vec<u8>, FetchError>> + Send {
        self.asked.lock().unwrap().push(url.to_string());
        let found = self.bodies.lock().unwrap().get(url.as_str()).cloned();
        std::future::ready(found.ok_or_else(|| FetchError::Status {
            url: url.clone(),
            status: 404,
        }))
    }
}

fn season(year: u16) -> Season {
    Season::new(year).unwrap()
}

fn zipped(csv: &str) -> Vec<u8> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut buffer);
    zip.start_file("season.csv", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(csv.as_bytes()).unwrap();
    zip.finish().unwrap();
    buffer.into_inner()
}

/// MoneyPuck pages for 2024: McDavid's games moved into Buffalo's opener and a
/// Toronto playoff game, so skater lines join games in the file; the NHL's schedule
/// has the opener's result.
fn moneypuck_2024(pages: &Pages) {
    pages.put(&moneypuck::team_games_url(), TEAM_GAMES);
    let skaters = SKATER_GAMES
        .replace(
            ",2024020008,EDM,WPG,HOME,20241009,",
            ",2024020001,BUF,NJD,HOME,20241004,",
        )
        .replace(
            ",2024020036,EDM,CHI,HOME,20241012,",
            ",2024030111,TOR,OTT,HOME,20250420,",
        );
    pages.put(&moneypuck::skater_games_url(season(2024)), zipped(&skaters));
    pages.put(
        &nhl::club_schedule_url(TeamCode::parse("BUF").unwrap(), season(2024)),
        r#"{"games": [{"id": 2024020001, "gameType": 2, "gameDate": "2024-10-04",
            "gameState": "OFF", "homeTeam": {"abbrev": "BUF", "score": 1},
            "awayTeam": {"abbrev": "NJD", "score": 4}, "gameOutcome": {"lastPeriodType": "REG"}}]}"#,
    );
}

fn plan(sources: Vec<SourceKind>, seasons: &[u16]) -> Plan {
    Plan {
        sources,
        seasons: seasons.iter().map(|&y| season(y)).collect(),
        again: false,
    }
}

#[tokio::test]
async fn loads_game_logs_and_resumes_only_what_failed() {
    let test = TestDb::new().await;
    let pages = Pages::default();
    moneypuck_2024(&pages);

    // 2023's skater file is missing, so that season fails and 2024 still loads.
    let outcome = backfill::run(
        &pages,
        &test.db,
        &plan(vec![SourceKind::MoneyPuck], &[2023, 2024]),
    )
    .await
    .unwrap();
    assert!(!outcome.is_success());
    assert_eq!(outcome.loaded.len(), 1);
    assert_eq!(outcome.loaded[0].1, season(2024));
    assert_eq!(outcome.failed[0].1, season(2023));
    assert!(
        outcome.failed[0].2.contains("404"),
        "{}",
        outcome.failed[0].2
    );

    let jobs = test.db.backfill_jobs().await.unwrap();
    let statuses: Vec<_> = jobs
        .iter()
        .map(|j| (j.season.start_year(), j.status))
        .collect();
    // Newest first.
    assert_eq!(
        statuses,
        [(2024, JobStatus::Done), (2023, JobStatus::Failed)]
    );
    assert!(jobs[0].rows_written.unwrap() > 0);

    // Both game types are stored at game grain, with the NHL's result on the game.
    let key = |game_type| SnapshotKey {
        source: "moneypuck".into(),
        season: season(2024),
        game_type,
        dates: None,
    };
    let regular = test
        .db
        .snapshot(&key(GameType::Regular))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(regular.skaters.len(), 4);
    assert_eq!(regular.team_stats.len(), 8);
    let playoffs = test
        .db
        .snapshot(&key(GameType::Playoffs))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(playoffs.team_stats.len(), 8);
    let coverage = test.db.coverage().await.unwrap();
    assert!(
        coverage
            .iter()
            .filter(|c| c.season == season(2024))
            .all(|c| c.grain == Grain::Game && c.games.is_some()),
        "{coverage:?}"
    );
    let score: (i16, i16) = {
        let row = test
            .client()
            .await
            .query_one(
                "SELECT home_goals, away_goals FROM games WHERE id = 2024020001",
                &[],
            )
            .await
            .unwrap();
        (row.get(0), row.get(1))
    };
    assert_eq!(score, (1, 4));

    // The next run tries only 2023; once its file appears, it loads.
    let skaters_2023 = SKATER_GAMES.replace(",2024,", ",2023,").replace(
        ",2024020008,EDM,WPG,HOME,20241009,",
        ",2023020010,NYR,BUF,AWAY,20231012,",
    );
    pages.put(
        &moneypuck::skater_games_url(season(2023)),
        zipped(&skaters_2023),
    );
    let before = pages.asked_for("skaters/2024.zip");
    let outcome = backfill::run(
        &pages,
        &test.db,
        &plan(vec![SourceKind::MoneyPuck], &[2023, 2024]),
    )
    .await
    .unwrap();
    assert!(outcome.is_success(), "{:?}", outcome.failed);
    assert_eq!(outcome.loaded.len(), 1);
    assert_eq!(pages.asked_for("skaters/2024.zip"), before);
    let jobs = test.db.backfill_jobs().await.unwrap();
    assert!(jobs.iter().all(|j| j.status == JobStatus::Done));
    assert_eq!(jobs[1].attempts, 2);
}

#[tokio::test]
async fn again_reloads_seasons_already_done() {
    let test = TestDb::new().await;
    let pages = Pages::default();
    moneypuck_2024(&pages);
    let once = plan(vec![SourceKind::MoneyPuck], &[2024]);
    backfill::run(&pages, &test.db, &once).await.unwrap();
    // Nothing left to do: no downloads.
    let before = pages.asked.lock().unwrap().len();
    let outcome = backfill::run(&pages, &test.db, &once).await.unwrap();
    assert_eq!(outcome.loaded, Vec::new());
    assert_eq!(pages.asked.lock().unwrap().len(), before);

    let again = Plan {
        again: true,
        ..once
    };
    let outcome = backfill::run(&pages, &test.db, &again).await.unwrap();
    assert_eq!(outcome.loaded.len(), 1);
    let jobs = test.db.backfill_jobs().await.unwrap();
    assert_eq!((jobs[0].status, jobs[0].attempts), (JobStatus::Done, 2));
}

#[tokio::test]
async fn runs_sources_side_by_side_and_reports_each() {
    let test = TestDb::new().await;
    let pages = Pages::default();
    moneypuck_2024(&pages);
    // Natural Stat Trick answers nothing here, so its season fails on its own.
    let outcome = backfill::run(
        &pages,
        &test.db,
        &plan(
            vec![SourceKind::MoneyPuck, SourceKind::NaturalStatTrick],
            &[2024],
        ),
    )
    .await
    .unwrap();
    assert_eq!(outcome.loaded.len(), 1);
    assert_eq!(outcome.failed.len(), 1);
    assert_eq!(outcome.failed[0].0, SourceKind::NaturalStatTrick);

    let table = StatusTable(&test.db.backfill_jobs().await.unwrap()).to_string();
    let lines: Vec<&str> = table.lines().collect();
    assert!(lines[0].starts_with("source"), "{table}");
    assert!(lines[1].starts_with("moneypuck  2024–25  done"), "{table}");
    assert!(
        lines[2].starts_with("nst        2024–25  failed"),
        "{table}"
    );
    assert!(lines[2].contains("404"), "{table}");
}

#[tokio::test]
async fn an_empty_plan_says_how_to_start() {
    let test = TestDb::new().await;
    let table = StatusTable(&test.db.backfill_jobs().await.unwrap()).to_string();
    assert_eq!(
        table,
        "No backfill has been planned yet. Run `iceplot backfill`.\n"
    );
}

#[test]
fn lists_every_season_in_a_range() {
    let seasons = Plan::seasons_between(season(2021), season(2026));
    assert_eq!(
        seasons.iter().map(|s| s.start_year()).collect::<Vec<_>>(),
        [2021, 2022, 2023, 2024, 2025, 2026]
    );
    assert_eq!(
        Plan::seasons_between(season(2026), season(2021)),
        Vec::new()
    );
}
