//! Storage behaviour against a real PostgreSQL (see `iceplot_db::testing`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::float_cmp)]

use chrono::{NaiveDate, Utc};
use iceplot_core::snapshot::{SNAPSHOT_FORMAT, TeamSeason};
use iceplot_core::{
    DateRange, GameType, OffIce, PlayerId, PlayerInfo, Position, Season, SeasonSnapshot, Situation,
    SkaterRecord, SkaterStats, SourceAttribution, Standings, TeamCode, TeamInfo, TeamRecord,
    TeamStats,
};
use iceplot_db::testing::TestDb;
use iceplot_db::{
    Db, DbError, Decision, Game, GameLogs, Grain, JobStatus, SkaterGame, SnapshotKey, TeamGame,
};
use pretty_assertions::assert_eq;

const MONEYPUCK: (&str, &str) = ("MoneyPuck.com", "https://moneypuck.com/data.htm");
const NHL: (&str, &str) = ("NHL.com", "https://www.nhl.com/standings");
const OPENER: u32 = 2_024_020_001;
const SECOND: u32 = 2_024_020_002;

fn team(code: &str) -> TeamCode {
    TeamCode::parse(code).unwrap()
}

fn season(year: u16) -> Season {
    Season::new(year).unwrap()
}

fn attribution((name, url): (&str, &str)) -> SourceAttribution {
    SourceAttribution {
        name: name.into(),
        url: url.into(),
    }
}

fn player(id: u32, name: &str, code: &str, position: Position) -> PlayerInfo {
    PlayerInfo {
        id: PlayerId(id),
        name: name.into(),
        team: team(code),
        position,
    }
}

/// Whole counts and fractional amounts, distinct per player so a mix-up shows.
fn skater_stats(seed: u32, games: u32) -> SkaterStats {
    let n = f64::from(seed);
    SkaterStats {
        games_played: games,
        toi_seconds: 1000.5 + n,
        goals: n,
        primary_assists: n + 1.0,
        secondary_assists: 2.0,
        shots_on_goal: 10.0 + n,
        shot_attempts: 20.0 + n,
        ixg: 1.25 + n / 4.0,
        cf: 300.0 + n,
        ca: 280.0,
        gf: 12.0,
        ga: 9.0,
        xgf: 11.5,
        xga: 10.25,
        oz_starts: 40.0,
        dz_starts: 35.0,
        off_ice: Some(OffIce {
            cf: 900.0,
            ca: 950.0,
            xgf: 30.5,
            xga: 31.0,
        }),
        ..SkaterStats::default()
    }
}

fn team_stats(seed: u32, games: u32) -> TeamStats {
    let n = f64::from(seed);
    TeamStats {
        games_played: games,
        toi_seconds: 3600.0 * f64::from(games),
        gf: 3.0 + n,
        ga: 2.0,
        xgf: 2.75,
        xga: 2.5,
        cf: 60.0,
        ca: 55.0,
        sf: 30.0,
        sa: 28.0,
        hdcf: 10.0,
        hdca: 9.0,
    }
}

fn team_season(code: &str, standings: Option<Standings>) -> TeamSeason {
    TeamSeason {
        info: TeamInfo {
            code: team(code),
            name: format!("{code} Hockey Club"),
            conference: Some("Western".into()),
            division: Some("Pacific".into()),
        },
        standings,
    }
}

fn standings(points: u32) -> Standings {
    Standings {
        games_played: 82,
        wins: 50,
        losses: 25,
        ot_losses: 7,
        points,
    }
}

/// A season as the database returns it: teams by code, lines by situation then id,
/// the statistics source first among the attributions.
fn snapshot(year: u16) -> SeasonSnapshot {
    let skaters = [Situation::All, Situation::FiveOnFive]
        .into_iter()
        .flat_map(|situation| {
            [
                (8_478_402, "Connor McDavid", "EDM", Position::Center),
                (8_480_800, "Quinn Hughes", "VAN", Position::Defense),
            ]
            .into_iter()
            .map(move |(id, name, code, position)| SkaterRecord {
                player: player(id, name, code, position),
                situation,
                stats: skater_stats(id % 100 + situation_seed(situation), 82),
            })
        })
        .collect::<Vec<_>>();
    let mut sorted = skaters;
    sorted.sort_by_key(|r| (r.situation.id(), r.player.id));
    let mut team_lines = [Situation::All, Situation::FiveOnFive]
        .into_iter()
        .flat_map(|situation| {
            ["EDM", "VAN"].map(|code| TeamRecord {
                team: team(code),
                situation,
                stats: team_stats(situation_seed(situation), 82),
            })
        })
        .collect::<Vec<_>>();
    team_lines.sort_by_key(|r| (r.situation.id(), r.team));
    SeasonSnapshot {
        format: SNAPSHOT_FORMAT,
        season: season(year),
        generated_at: Utc::now(),
        sources: vec![attribution(MONEYPUCK), attribution(NHL)],
        teams: vec![
            team_season("EDM", Some(standings(107))),
            team_season("VAN", Some(standings(109))),
        ],
        skaters: sorted,
        team_stats: team_lines,
    }
}

fn situation_seed(situation: Situation) -> u32 {
    match situation {
        Situation::All => 0,
        Situation::FiveOnFive => 1,
        Situation::FiveOnFour => 2,
        Situation::FourOnFive => 3,
    }
}

fn key(source: &str, year: u16) -> SnapshotKey {
    SnapshotKey {
        source: source.into(),
        season: season(year),
        game_type: GameType::Regular,
        dates: None,
    }
}

async fn read(db: &Db, key: &SnapshotKey) -> SeasonSnapshot {
    db.snapshot(key).await.unwrap().expect("a snapshot")
}

/// Compares everything but the load time, which the database assigns.
fn assert_same(mut actual: SeasonSnapshot, expected: &SeasonSnapshot) {
    actual.generated_at = expected.generated_at;
    assert_eq!(&actual, expected);
}

#[tokio::test]
async fn migrations_are_idempotent_and_edits_are_refused() {
    let test = TestDb::new().await;
    assert_eq!(test.db.migrate().await.unwrap(), Vec::<i32>::new());

    let client = test.client().await;
    let applied: String = client
        .query_one(
            "SELECT checksum FROM schema_migrations WHERE version = 1",
            &[],
        )
        .await
        .unwrap()
        .get(0);
    let set_checksum = |checksum: String| {
        let client = &client;
        async move {
            client
                .execute(
                    "UPDATE schema_migrations SET checksum = $1::text WHERE version = 1",
                    &[&checksum],
                )
                .await
                .unwrap();
        }
    };

    set_checksum("edited".into()).await;
    assert!(matches!(
        test.db.migrate().await,
        Err(DbError::MigrationChanged { version: 1, .. })
    ));

    set_checksum(applied).await;
    client
        .execute(
            "INSERT INTO schema_migrations (version, name, checksum) VALUES (99, 'future', 'x')",
            &[],
        )
        .await
        .unwrap();
    assert!(matches!(
        test.db.migrate().await,
        Err(DbError::UnknownMigration(99))
    ));
}

#[tokio::test]
async fn sources_are_listed_by_rank() {
    let test = TestDb::new().await;
    let ids: Vec<String> = test
        .db
        .sources()
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(ids, ["moneypuck", "nst", "nhl"]);
    test.db.ping().await.unwrap();
}

#[tokio::test]
async fn season_totals_round_trip() {
    let test = TestDb::new().await;
    assert_eq!(test.db.version().await.unwrap().run, 0);
    assert!(
        test.db
            .snapshot(&key("moneypuck", 2024))
            .await
            .unwrap()
            .is_none()
    );

    let written = snapshot(2024);
    let report = test
        .db
        .write_season("moneypuck", GameType::Regular, &written)
        .await
        .unwrap();
    assert_eq!((report.skater_rows, report.team_rows), (4, 4));

    assert_same(read(&test.db, &key("moneypuck", 2024)).await, &written);
    assert!(test.db.snapshot(&key("nst", 2024)).await.unwrap().is_none());
    let playoffs = SnapshotKey {
        game_type: GameType::Playoffs,
        ..key("moneypuck", 2024)
    };
    assert!(test.db.snapshot(&playoffs).await.unwrap().is_none());

    let version = test.db.version().await.unwrap();
    assert_eq!(version.run, report.run);
    assert!(version.updated_at.is_some());

    let coverage = test.db.coverage().await.unwrap();
    assert_eq!(coverage.len(), 1);
    let c = &coverage[0];
    assert_eq!(
        (
            c.source.as_str(),
            c.season,
            c.grain,
            c.skater_rows,
            c.team_rows
        ),
        ("moneypuck", season(2024), Grain::Season, 4, 4)
    );
    // In the catalogue's order, which leads with 5v5.
    assert_eq!(c.situations, [Situation::FiveOnFive, Situation::All]);
    assert_eq!(c.games, None);
}

#[tokio::test]
async fn a_reload_replaces_the_season_and_bumps_the_version() {
    let test = TestDb::new().await;
    let first = test
        .db
        .write_season("moneypuck", GameType::Regular, &snapshot(2024))
        .await
        .unwrap();

    let mut smaller = snapshot(2024);
    smaller
        .skaters
        .retain(|r| r.player.id == PlayerId(8_478_402));
    smaller.team_stats.retain(|r| r.situation == Situation::All);
    smaller.skaters[0].stats.goals = 64.0;
    let second = test
        .db
        .write_season("moneypuck", GameType::Regular, &smaller)
        .await
        .unwrap();

    assert!(second.run > first.run);
    assert_eq!(test.db.version().await.unwrap().run, second.run);
    assert_same(read(&test.db, &key("moneypuck", 2024)).await, &smaller);
}

#[tokio::test]
async fn sources_never_mix_and_other_seasons_are_untouched() {
    let test = TestDb::new().await;
    let moneypuck = snapshot(2024);
    test.db
        .write_season("moneypuck", GameType::Regular, &moneypuck)
        .await
        .unwrap();
    test.db
        .write_season("moneypuck", GameType::Regular, &snapshot(2023))
        .await
        .unwrap();

    let mut nst = snapshot(2024);
    nst.sources = vec![attribution((
        "Natural Stat Trick",
        "https://www.naturalstattrick.com",
    ))];
    nst.teams.clear();
    nst.skaters.truncate(1);
    nst.skaters[0].stats.goals = 1.0;
    test.db
        .write_season("nst", GameType::Regular, &nst)
        .await
        .unwrap();

    // MoneyPuck's lines are as written; the teams NHL.com vouched for keep their
    // names and standings even though the NST load listed none.
    assert_same(read(&test.db, &key("moneypuck", 2024)).await, &moneypuck);
    let from_nst = read(&test.db, &key("nst", 2024)).await;
    assert_eq!(from_nst.skaters, nst.skaters);
    assert_eq!(from_nst.teams, moneypuck.teams);
    assert_eq!(
        from_nst.sources,
        [
            attribution(("Natural Stat Trick", "https://www.naturalstattrick.com")),
            attribution(NHL)
        ]
    );
    assert_eq!(
        read(&test.db, &key("moneypuck", 2023)).await.season,
        season(2023)
    );
}

#[tokio::test]
async fn teams_without_a_source_fall_back_to_the_directory_and_keep_standings() {
    let test = TestDb::new().await;
    let mut bare = snapshot(2024);
    bare.sources = vec![attribution(MONEYPUCK)];
    bare.teams.clear();
    test.db
        .write_season("moneypuck", GameType::Regular, &bare)
        .await
        .unwrap();
    let teams = read(&test.db, &key("moneypuck", 2024)).await.teams;
    assert_eq!(
        teams,
        [
            TeamSeason {
                info: TeamInfo::fallback(team("EDM")),
                standings: None
            },
            TeamSeason {
                info: TeamInfo::fallback(team("VAN")),
                standings: None
            }
        ]
    );

    // A sourced load fills them in; a later one without standings keeps them.
    test.db
        .write_season("moneypuck", GameType::Regular, &snapshot(2024))
        .await
        .unwrap();
    let mut no_standings = snapshot(2024);
    for t in &mut no_standings.teams {
        t.standings = None;
        t.info.name = format!("{} renamed", t.info.code);
    }
    test.db
        .write_season("moneypuck", GameType::Regular, &no_standings)
        .await
        .unwrap();
    let teams = read(&test.db, &key("moneypuck", 2024)).await.teams;
    assert_eq!(teams[0].info.name, "EDM renamed");
    assert_eq!(teams[0].standings, Some(standings(107)));
}

#[tokio::test]
async fn a_player_takes_the_name_and_position_of_their_latest_season() {
    let test = TestDb::new().await;
    let named = |year: u16, name: &str, position: Position| {
        let mut s = snapshot(year);
        for r in &mut s.skaters {
            if r.player.id == PlayerId(8_480_800) {
                r.player.name = name.into();
                r.player.position = position;
            }
        }
        s
    };
    let hughes = |s: SeasonSnapshot| {
        let r = s
            .skaters
            .into_iter()
            .find(|r| r.player.id == PlayerId(8_480_800))
            .unwrap();
        (r.player.name, r.player.position)
    };

    let db = &test.db;
    db.write_season(
        "moneypuck",
        GameType::Regular,
        &named(2024, "Quinn Hughes", Position::Defense),
    )
    .await
    .unwrap();
    // An older season does not overwrite the newer identity...
    db.write_season(
        "moneypuck",
        GameType::Regular,
        &named(2020, "Q. Hughes", Position::Center),
    )
    .await
    .unwrap();
    assert_eq!(
        hughes(read(db, &key("moneypuck", 2024)).await),
        ("Quinn Hughes".into(), Position::Defense)
    );
    // ...but the season's own lines keep the position they were recorded with.
    assert_eq!(
        hughes(read(db, &key("moneypuck", 2020)).await),
        ("Quinn Hughes".into(), Position::Center)
    );
    // A newer season does.
    db.write_season(
        "moneypuck",
        GameType::Regular,
        &named(2025, "Quinn Hughes Jr", Position::Defense),
    )
    .await
    .unwrap();
    assert_eq!(
        hughes(read(db, &key("moneypuck", 2024)).await).0,
        "Quinn Hughes Jr"
    );
}

fn date(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(if month >= 9 { 2024 } else { 2025 }, month, day).unwrap()
}

fn game(id: u32, on: NaiveDate, home: &str, away: &str) -> Game {
    Game {
        id,
        date: on,
        home: team(home),
        away: team(away),
        score: Some((4, 2)),
        decided_in: Some(Decision::Regulation),
    }
}

fn skater_game(game_id: u32, id: u32, code: &str, goals: f64) -> SkaterGame {
    SkaterGame {
        game_id,
        situation: Situation::All,
        player: player(id, &format!("Player {id}"), code, Position::Center),
        stats: SkaterStats {
            games_played: 1,
            toi_seconds: 1200.5,
            goals,
            shots_on_goal: 4.0,
            ixg: 0.5,
            xgf: 1.25,
            off_ice: Some(OffIce {
                cf: 10.0,
                ca: 12.0,
                xgf: 0.5,
                xga: 0.75,
            }),
            ..SkaterStats::default()
        },
    }
}

fn team_game(game_id: u32, code: &str, gf: f64) -> TeamGame {
    TeamGame {
        game_id,
        situation: Situation::All,
        team: team(code),
        stats: TeamStats {
            games_played: 1,
            toi_seconds: 3600.0,
            gf,
            xgf: 2.5,
            ..TeamStats::default()
        },
    }
}

/// Two EDM games: a home win over VAN, then a road game at CGY in which player 2
/// has moved from VAN to CGY.
fn two_games() -> GameLogs {
    GameLogs {
        season: Some(season(2024)),
        game_type: GameType::Regular,
        teams: Vec::new(),
        games: vec![
            game(OPENER, date(10, 8), "EDM", "VAN"),
            game(SECOND, date(10, 10), "CGY", "EDM"),
        ],
        skaters: vec![
            skater_game(OPENER, 1, "EDM", 2.0),
            skater_game(OPENER, 2, "VAN", 0.0),
            skater_game(SECOND, 1, "EDM", 1.0),
            skater_game(SECOND, 2, "CGY", 1.0),
        ],
        team_games: vec![
            team_game(OPENER, "EDM", 4.0),
            team_game(OPENER, "VAN", 2.0),
            team_game(SECOND, "EDM", 2.0),
        ],
    }
}

#[tokio::test]
async fn game_logs_roll_up_into_season_totals_and_date_ranges() {
    let test = TestDb::new().await;
    let report = test
        .db
        .write_games("moneypuck", &two_games())
        .await
        .unwrap();
    assert_eq!(
        (report.games, report.skater_rows, report.team_rows),
        (2, 4, 3)
    );

    let season_view = read(&test.db, &key("moneypuck", 2024)).await;
    let one = &season_view.skaters[0];
    assert_eq!(one.player.id, PlayerId(1));
    assert_eq!(one.stats.games_played, 2);
    assert_eq!(one.stats.goals, 3.0);
    assert_eq!(one.stats.toi_seconds, 2401.0);
    assert_eq!(one.stats.off_ice.unwrap().ca, 24.0);
    // Traded mid-season: listed with the team of their latest game.
    assert_eq!(season_view.skaters[1].player.team, team("CGY"));
    let edm = season_view
        .team_stats
        .iter()
        .find(|r| r.team == team("EDM"))
        .unwrap();
    assert_eq!((edm.stats.games_played, edm.stats.gf), (2, 6.0));
    assert_eq!(
        season_view
            .teams
            .iter()
            .map(|t| t.info.code)
            .collect::<Vec<_>>(),
        [team("CGY"), team("EDM"), team("VAN")]
    );

    let first_game_only = SnapshotKey {
        dates: Some(DateRange::new(date(10, 1), date(10, 9)).unwrap()),
        ..key("moneypuck", 2024)
    };
    let early = read(&test.db, &first_game_only).await;
    assert_eq!(early.skaters.len(), 2);
    assert_eq!(early.skaters[0].stats.goals, 2.0);
    assert_eq!(early.skaters[1].player.team, team("VAN"));
    assert_eq!(early.team_stats.len(), 2);

    // The range view and the stored rollup agree over the whole season.
    let everything = SnapshotKey {
        dates: Some(DateRange::new(date(9, 1), date(6, 30)).unwrap()),
        ..key("moneypuck", 2024)
    };
    let mut whole = read(&test.db, &everything).await;
    whole.generated_at = season_view.generated_at;
    assert_eq!(whole, season_view);

    let coverage = test.db.coverage().await.unwrap();
    assert_eq!(coverage[0].grain, Grain::Game);
    assert_eq!(
        coverage[0].games,
        Some(DateRange::new(date(10, 8), date(10, 10)).unwrap())
    );
}

#[tokio::test]
async fn reloading_a_game_replaces_its_lines() {
    let test = TestDb::new().await;
    test.db
        .write_games("moneypuck", &two_games())
        .await
        .unwrap();
    let mut corrected = two_games();
    corrected.games.truncate(1);
    corrected.skaters.retain(|r| r.game_id == OPENER);
    corrected.skaters[0].stats.goals = 3.0;
    corrected.team_games.retain(|r| r.game_id == OPENER);
    test.db.write_games("moneypuck", &corrected).await.unwrap();

    let one = read(&test.db, &key("moneypuck", 2024)).await.skaters[0].clone();
    assert_eq!((one.stats.games_played, one.stats.goals), (2, 4.0));
}

#[tokio::test]
async fn grains_do_not_mix() {
    let test = TestDb::new().await;
    test.db
        .write_season("nst", GameType::Regular, &snapshot(2024))
        .await
        .unwrap();
    let ranged = SnapshotKey {
        dates: Some(DateRange::new(date(10, 1), date(10, 9)).unwrap()),
        ..key("nst", 2024)
    };
    assert!(matches!(
        test.db.snapshot(&ranged).await,
        Err(DbError::NoGameLogs { .. })
    ));

    test.db
        .write_games("moneypuck", &two_games())
        .await
        .unwrap();
    assert!(matches!(
        test.db
            .write_season("moneypuck", GameType::Regular, &snapshot(2024))
            .await,
        Err(DbError::Invalid(_))
    ));
}

#[tokio::test]
async fn a_failed_load_is_recorded_and_changes_nothing() {
    let test = TestDb::new().await;
    let good = snapshot(2024);
    let first = test
        .db
        .write_season("moneypuck", GameType::Regular, &good)
        .await
        .unwrap();

    let mut bad = snapshot(2024);
    bad.skaters[1].stats.goals = 2.5;
    let error = test
        .db
        .write_season("moneypuck", GameType::Regular, &bad)
        .await
        .unwrap_err();
    assert!(
        matches!(
            error,
            DbError::NotACount {
                column: "goals",
                ..
            }
        ),
        "{error}"
    );

    assert_same(read(&test.db, &key("moneypuck", 2024)).await, &good);
    assert_eq!(test.db.version().await.unwrap().run, first.run);
    let row = test
        .client()
        .await
        .query_one(
            "SELECT status, error FROM ingest_runs ORDER BY id DESC LIMIT 1",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(row.get::<_, &str>(0), "failed");
    assert!(row.get::<_, &str>(1).contains("goals"));
}

#[tokio::test]
async fn bad_input_is_refused_before_a_run_starts() {
    let test = TestDb::new().await;
    assert!(matches!(
        test.db
            .write_season("someone", GameType::Regular, &snapshot(2024))
            .await,
        Err(DbError::UnknownSource(_))
    ));
    let mut empty = snapshot(2024);
    empty.skaters.clear();
    assert!(matches!(
        test.db
            .write_season("moneypuck", GameType::Regular, &empty)
            .await,
        Err(DbError::Invalid(_))
    ));
    let mut stray = two_games();
    stray.skaters[0].game_id = 1;
    assert!(matches!(
        test.db.write_games("moneypuck", &stray).await,
        Err(DbError::Invalid(_))
    ));
    let runs: i64 = test
        .client()
        .await
        .query_one("SELECT count(*) FROM ingest_runs", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(runs, 0);
}

/// Real snapshot files read back unchanged, but for the order of their lines and the
/// players' names, which follow each player's latest season.
///
/// Opt in with `ICEPLOT_SNAPSHOT_DIR=../../../data cargo test -- --ignored`.
#[tokio::test]
#[ignore = "needs snapshot files; set ICEPLOT_SNAPSHOT_DIR"]
async fn real_snapshots_round_trip() {
    let dir = std::env::var("ICEPLOT_SNAPSHOT_DIR").expect("ICEPLOT_SNAPSHOT_DIR");
    let test = TestDb::new().await;
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no snapshot files");
    let normalize = |mut s: SeasonSnapshot| {
        s.generated_at = chrono::DateTime::UNIX_EPOCH;
        s.teams.sort_by_key(|t| t.info.code);
        s.skaters.sort_by_key(|r| (r.situation.id(), r.player.id));
        for r in &mut s.skaters {
            r.player.name.clear();
        }
        s.team_stats.sort_by_key(|r| (r.situation.id(), r.team));
        s
    };
    for path in &files {
        let written: SeasonSnapshot =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        test.db
            .write_season("moneypuck", GameType::Regular, &written)
            .await
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
    for path in &files {
        let written: SeasonSnapshot =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let read = read(&test.db, &key("moneypuck", written.season.start_year())).await;
        assert_eq!(normalize(read), normalize(written), "{}", path.display());
    }
}

#[tokio::test]
async fn backfill_jobs_survive_a_run_that_stops_part_way() {
    let test = TestDb::new().await;
    let db = &test.db;
    let s = |y| Season::new(y).unwrap();
    db.plan_backfill("nst", &[s(2022), s(2023), s(2024)], false)
        .await
        .unwrap();
    assert_eq!(
        db.backfill_todo("nst", &[s(2022), s(2023), s(2024)])
            .await
            .unwrap(),
        [s(2024), s(2023), s(2022)]
    );
    // A run loads 2024, fails 2023, and dies while loading 2022.
    db.start_backfill_job("nst", s(2024)).await.unwrap();
    db.finish_backfill_job("nst", s(2024), 1234).await.unwrap();
    db.start_backfill_job("nst", s(2023)).await.unwrap();
    db.fail_backfill_job("nst", s(2023), "HTTP 503")
        .await
        .unwrap();
    db.start_backfill_job("nst", s(2022)).await.unwrap();

    let jobs = db.backfill_jobs().await.unwrap();
    let state: Vec<_> = jobs
        .iter()
        .map(|j| {
            (
                j.season.start_year(),
                j.status,
                j.rows_written,
                j.error.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        state,
        [
            (2024, JobStatus::Done, Some(1234), None),
            (2023, JobStatus::Failed, None, Some("HTTP 503")),
            (2022, JobStatus::Running, None, None),
        ]
    );
    // The next run retries the failure and the season that never finished.
    assert_eq!(
        db.backfill_todo("nst", &[s(2022), s(2023), s(2024)])
            .await
            .unwrap(),
        [s(2023), s(2022)]
    );
    // Only the seasons asked about count, and planning again changes nothing done.
    assert_eq!(db.backfill_todo("nst", &[s(2024)]).await.unwrap(), []);
    db.plan_backfill("nst", &[s(2024)], false).await.unwrap();
    assert_eq!(db.backfill_jobs().await.unwrap()[0].status, JobStatus::Done);
    // A source's jobs are its own.
    assert_eq!(db.backfill_todo("moneypuck", &[s(2024)]).await.unwrap(), []);
}

#[tokio::test]
async fn backfill_refuses_jobs_that_were_never_planned() {
    let test = TestDb::new().await;
    let season = Season::new(2024).unwrap();
    let err = test
        .db
        .start_backfill_job("moneypuck", season)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("plan it first"), "{err}");
    // Unknown sources are refused by the database itself.
    assert!(
        test.db
            .plan_backfill("espn", &[season], false)
            .await
            .is_err()
    );
}
