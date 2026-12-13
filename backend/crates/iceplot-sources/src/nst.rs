//! Natural Stat Trick HTML tables.
//!
//! NST publishes rich, free tables for personal use. Its robots.txt asks crawlers to
//! wait 240 seconds between requests, which the default client honours, and NST sits
//! behind Cloudflare, which refuses many automated clients outright: such refusals
//! surface as [`crate::FetchError::Blocked`] with guidance, never as silent empty data.
//!
//! The dependable route is [`crate::saved::SavedPages`]: a person opens the pages
//! listed by [`season_pages`] in their own browser, saves them, and the ingest reads
//! the files instead of contacting NST at all.
//!
//! Skater numbers come from two tables (individual and on-ice) joined on the NHL
//! player id found in each row's player link.

use std::collections::HashMap;

use iceplot_core::{
    PlayerId, PlayerInfo, Season, Situation, SkaterRecord, SkaterStats, SourceAttribution,
    TeamCode, TeamRecord, TeamStats,
};
use scraper::{ElementRef, Html, Selector};
use url::Url;

use crate::SourceError;
use crate::table::{RowRef, Table, TableError};

pub const NAME: &str = "Natural Stat Trick";
const BASE: &str = "https://www.naturalstattrick.com/";

pub fn attribution() -> SourceAttribution {
    SourceAttribution {
        name: "Natural Stat Trick".into(),
        url: "https://www.naturalstattrick.com".into(),
    }
}

/// Which of NST's two skater tables to request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerTable {
    Individual,
    OnIce,
}

fn sit_param(situation: Situation) -> &'static str {
    match situation {
        Situation::All => "all",
        Situation::FiveOnFive => "5v5",
        Situation::FiveOnFour => "5v4",
        Situation::FourOnFive => "4v5",
    }
}

fn url(page: &str, params: &[(&str, &str)]) -> Url {
    let mut url = Url::parse(BASE)
        .and_then(|b| b.join(page))
        .unwrap_or_else(|_| unreachable!("constant NST URL is valid"));
    url.query_pairs_mut().extend_pairs(params);
    url
}

pub fn players_url(season: Season, situation: Situation, table: PlayerTable) -> Url {
    let id = season.nhl_id().to_string();
    let stdoi = match table {
        PlayerTable::Individual => "std",
        PlayerTable::OnIce => "oi",
    };
    url(
        "playerteams.php",
        &[
            ("fromseason", &id),
            ("thruseason", &id),
            ("stype", "2"),
            ("sit", sit_param(situation)),
            ("score", "all"),
            ("stdoi", stdoi),
            ("rate", "n"),
            ("team", "ALL"),
            ("pos", "S"),
            ("loc", "B"),
            ("toi", "0"),
            ("gpfilt", "none"),
            ("lines", "single"),
            ("draftteam", "ALL"),
        ],
    )
}

pub fn teams_url(season: Season, situation: Situation) -> Url {
    let id = season.nhl_id().to_string();
    url(
        "teamtable.php",
        &[
            ("fromseason", &id),
            ("thruseason", &id),
            ("stype", "2"),
            ("sit", sit_param(situation)),
            ("score", "all"),
            ("rate", "n"),
            ("team", "all"),
            ("loc", "B"),
        ],
    )
}

/// One NST page needed for a season, and the file name it is saved under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonPage {
    pub url: Url,
    pub file_name: String,
}

/// Every page [`crate::ingest_season`] reads from NST for one season: for each game
/// state, the individual and on-ice skater tables and the team table.
pub fn season_pages(season: Season) -> Vec<SeasonPage> {
    Situation::ALL
        .into_iter()
        .flat_map(|situation| {
            [
                players_url(season, situation, PlayerTable::Individual),
                players_url(season, situation, PlayerTable::OnIce),
                teams_url(season, situation),
            ]
        })
        .filter_map(|url| {
            let file_name = saved_file_name(&url)?;
            Some(SeasonPage { url, file_name })
        })
        .collect()
}

/// The file a saved copy of an NST page is expected under, such as
/// `20242025-5v5-skaters-individual.html`. `None` for pages the ingest never reads.
pub fn saved_file_name(url: &Url) -> Option<String> {
    if url.host_str() != Some("www.naturalstattrick.com") {
        return None;
    }
    let query: HashMap<_, _> = url.query_pairs().collect();
    let season = query.get("fromseason")?;
    if query.get("thruseason") != Some(season) || !season.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let situation = match query.get("sit")?.as_ref() {
        sit @ ("all" | "5v5" | "5v4" | "4v5") => sit.to_owned(),
        _ => return None,
    };
    let table = match (url.path(), query.get("stdoi").map(AsRef::as_ref)) {
        ("/playerteams.php", Some("std")) => "skaters-individual",
        ("/playerteams.php", Some("oi")) => "skaters-on-ice",
        ("/teamtable.php", None) => "teams",
        _ => return None,
    };
    Some(format!("{season}-{situation}-{table}.html"))
}

fn selector(css: &str) -> Selector {
    Selector::parse(css).unwrap_or_else(|_| unreachable!("constant selector `{css}` is valid"))
}

fn cell_text(cell: ElementRef<'_>) -> String {
    let joined: String = cell.text().collect();
    // Collapse internal whitespace, including non-breaking spaces from &nbsp;.
    joined
        .split(|c: char| c.is_whitespace())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Extracts `table#<id>` as a [`Table`], plus the first link of each body row.
fn extract_table(html: &str, id: &str) -> Result<(Table, Vec<Option<String>>), SourceError> {
    let document = Html::parse_document(html);
    let table = document.select(&selector(&format!("table#{id}"))).next().ok_or_else(|| {
        let title = document
            .select(&selector("title"))
            .next()
            .map(cell_text)
            .unwrap_or_default();
        SourceError::format(
            NAME,
            format!("page has no `{id}` table (page title: `{title}`); the layout may have changed or access was refused"),
        )
    })?;
    let headers = table.select(&selector("thead th")).map(cell_text).collect();
    let mut rows = Vec::new();
    let mut links = Vec::new();
    for tr in table.select(&selector("tbody tr")) {
        rows.push(tr.select(&selector("td")).map(cell_text).collect());
        links.push(
            tr.select(&selector("a[href]"))
                .next()
                .and_then(|a| a.value().attr("href"))
                .map(str::to_owned),
        );
    }
    Ok((Table::new(headers, rows), links))
}

fn player_id_from_href(href: &str) -> Option<PlayerId> {
    let absolute = Url::parse(BASE).ok()?.join(href).ok()?;
    absolute
        .query_pairs()
        .find(|(k, _)| k == "playerid")
        .and_then(|(_, v)| v.parse().ok())
        .map(PlayerId)
}

/// NST lists every team a traded player suited up for ("BOS, T.B"); the last is current.
fn current_team(row: &RowRef<'_>, raw: &str) -> Result<TeamCode, TableError> {
    let last = raw.rsplit(',').next().unwrap_or(raw);
    TeamCode::parse(last).map_err(|e| row.invalid(e.to_string()))
}

struct Individual {
    info: PlayerInfo,
    games_played: u32,
    toi_seconds: f64,
    stats: SkaterStats,
}

fn parse_individual(
    table: &Table,
    links: &[Option<String>],
) -> Result<Vec<Individual>, TableError> {
    let c = |name: &str| table.col(name);
    let (player, team, position, gp, toi) = (
        c("Player")?,
        c("Team")?,
        c("Position")?,
        c("GP")?,
        c("TOI")?,
    );
    let cols = [
        c("Goals")?,
        c("First Assists")?,
        c("Second Assists")?,
        c("Shots")?,
        c("iCF")?,
        c("ixG")?,
        c("Hits")?,
        c("Takeaways")?,
        c("Giveaways")?,
        c("Shots Blocked")?,
        c("Total Penalties")?,
        c("Penalties Drawn")?,
        c("Faceoffs Won")?,
        c("Faceoffs Lost")?,
    ];
    let mut out = Vec::new();
    for (row, link) in table.rows().zip(links) {
        let Some(id) = link.as_deref().and_then(player_id_from_href) else {
            tracing::warn!(
                row = row.number,
                name = row.text(player),
                "NST row without a player id; skipped"
            );
            continue;
        };
        let v: Vec<f64> = cols
            .iter()
            .map(|&col| row.count(col))
            .collect::<Result<_, _>>()?;
        let [
            goals,
            a1,
            a2,
            sog,
            icf,
            ixg,
            hits,
            tk,
            gv,
            blk,
            pen,
            pend,
            fow,
            fol,
        ] = v[..]
        else {
            unreachable!("fixed-size column list")
        };
        let toi_seconds = row.f64(toi)? * 60.0;
        out.push(Individual {
            info: PlayerInfo {
                id,
                name: row.text(player).to_owned(),
                team: current_team(&row, row.text(team))?,
                position: row
                    .text(position)
                    .parse()
                    .map_err(|e: iceplot_core::DomainError| row.invalid(e.to_string()))?,
            },
            games_played: row.u32(gp)?,
            toi_seconds,
            stats: SkaterStats {
                goals,
                primary_assists: a1,
                secondary_assists: a2,
                shots_on_goal: sog,
                shot_attempts: icf,
                ixg,
                hits,
                takeaways: tk,
                giveaways: gv,
                blocks: blk,
                penalties_taken: pen,
                penalties_drawn: pend,
                faceoffs_won: fow,
                faceoffs_lost: fol,
                ..SkaterStats::default()
            },
        });
    }
    Ok(out)
}

struct OnIceLine([f64; 12]);

fn parse_on_ice(
    table: &Table,
    links: &[Option<String>],
) -> Result<HashMap<PlayerId, OnIceLine>, TableError> {
    let c = |name: &str| table.col(name);
    let cols = [
        c("CF")?,
        c("CA")?,
        c("SF")?,
        c("SA")?,
        c("GF")?,
        c("GA")?,
        c("xGF")?,
        c("xGA")?,
        c("HDCF")?,
        c("HDCA")?,
        c("Off. Zone Starts")?,
        c("Def. Zone Starts")?,
    ];
    let mut out = HashMap::new();
    for (row, link) in table.rows().zip(links) {
        let Some(id) = link.as_deref().and_then(player_id_from_href) else {
            continue;
        };
        let mut values = [0.0; 12];
        for (slot, &col) in values.iter_mut().zip(&cols) {
            *slot = row.count(col)?;
        }
        out.insert(id, OnIceLine(values));
    }
    Ok(out)
}

/// Joins NST's individual and on-ice tables for one situation.
///
/// Skaters missing from the on-ice table are dropped (with a warning) rather than
/// given zeros, which would distort every on-ice percentile.
pub fn parse_players(
    individual_html: &str,
    on_ice_html: &str,
    situation: Situation,
) -> Result<Vec<SkaterRecord>, SourceError> {
    let (ind_table, ind_links) = extract_table(individual_html, "players")?;
    let (oi_table, oi_links) = extract_table(on_ice_html, "players")?;
    let individuals = parse_individual(&ind_table, &ind_links).map_err(SourceError::table(NAME))?;
    let mut on_ice = parse_on_ice(&oi_table, &oi_links).map_err(SourceError::table(NAME))?;
    let mut records = Vec::with_capacity(individuals.len());
    for ind in individuals {
        let Some(OnIceLine([cf, ca, sf, sa, gf, ga, xgf, xga, hdcf, hdca, ozs, dzs])) =
            on_ice.remove(&ind.info.id)
        else {
            tracing::warn!(player = %ind.info.name, "missing from NST on-ice table; skipped");
            continue;
        };
        records.push(SkaterRecord {
            player: ind.info,
            situation,
            stats: SkaterStats {
                games_played: ind.games_played,
                toi_seconds: ind.toi_seconds,
                cf,
                ca,
                sf,
                sa,
                gf,
                ga,
                xgf,
                xga,
                hdcf,
                hdca,
                oz_starts: ozs,
                dz_starts: dzs,
                off_ice: None,
                ..ind.stats
            },
        });
    }
    if records.is_empty() {
        return Err(SourceError::Empty {
            source_name: NAME,
            what: format!("skaters ({situation})"),
        });
    }
    Ok(records)
}

pub fn parse_teams(html: &str, situation: Situation) -> Result<Vec<TeamRecord>, SourceError> {
    let (table, _) = extract_table(html, "teams")?;
    parse_team_rows(&table, situation).map_err(SourceError::table(NAME))
}

fn parse_team_rows(table: &Table, situation: Situation) -> Result<Vec<TeamRecord>, TableError> {
    let c = |name: &str| table.col(name);
    let (team, gp, toi) = (c("Team")?, c("GP")?, c("TOI")?);
    let cols = [
        c("GF")?,
        c("GA")?,
        c("xGF")?,
        c("xGA")?,
        c("CF")?,
        c("CA")?,
        c("SF")?,
        c("SA")?,
        c("HDCF")?,
        c("HDCA")?,
    ];
    table
        .rows()
        .map(|row| {
            let name = row.text(team);
            let code = TeamCode::from_full_name(name)
                .or_else(|| TeamCode::parse(name).ok())
                .ok_or_else(|| row.invalid(format!("unknown team `{name}`")))?;
            let v: Vec<f64> = cols
                .iter()
                .map(|&col| row.count(col))
                .collect::<Result<_, _>>()?;
            let [gf, ga, xgf, xga, cf, ca, sf, sa, hdcf, hdca] = v[..] else {
                unreachable!("fixed-size column list")
            };
            Ok(TeamRecord {
                team: code,
                situation,
                stats: TeamStats {
                    games_played: row.u32(gp)?,
                    toi_seconds: row.f64(toi)? * 60.0,
                    gf,
                    ga,
                    xgf,
                    xga,
                    cf,
                    ca,
                    sf,
                    sa,
                    hdcf,
                    hdca,
                },
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iceplot_core::Position;
    use pretty_assertions::assert_eq;

    const INDIVIDUAL: &str = include_str!("../tests/fixtures/nst_players_individual.html");
    const ON_ICE: &str = include_str!("../tests/fixtures/nst_players_on_ice.html");
    const TEAMS: &str = include_str!("../tests/fixtures/nst_teams.html");

    #[test]
    fn builds_urls_with_season_and_situation() {
        let season = Season::new(2024).unwrap();
        let url = players_url(season, Situation::FiveOnFour, PlayerTable::OnIce);
        let pairs: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(url.path(), "/playerteams.php");
        assert_eq!(pairs["fromseason"], "20242025");
        assert_eq!(pairs["sit"], "5v4");
        assert_eq!(pairs["stdoi"], "oi");
        assert_eq!(pairs["rate"], "n");
        let teams = teams_url(season, Situation::All);
        assert_eq!(teams.path(), "/teamtable.php");
        assert!(teams.as_str().contains("sit=all"));
    }

    #[test]
    fn lists_every_page_a_season_needs_with_distinct_file_names() {
        let pages = season_pages(Season::new(2024).unwrap());
        assert_eq!(pages.len(), Situation::ALL.len() * 3);
        let names: std::collections::HashSet<_> =
            pages.iter().map(|p| p.file_name.as_str()).collect();
        assert_eq!(names.len(), pages.len());
        assert!(names.contains("20242025-5v5-skaters-individual.html"));
        assert!(names.contains("20242025-4v5-skaters-on-ice.html"));
        assert!(names.contains("20242025-all-teams.html"));
    }

    #[test]
    fn saved_file_names_only_cover_pages_the_ingest_reads() {
        let other_host = Url::parse(
            "https://example.com/teamtable.php?fromseason=20242025&thruseason=20242025&sit=all",
        )
        .unwrap();
        assert_eq!(saved_file_name(&other_host), None);
        let range = Url::parse("https://www.naturalstattrick.com/teamtable.php?fromseason=20232024&thruseason=20242025&sit=all").unwrap();
        assert_eq!(saved_file_name(&range), None);
        let odd_state = Url::parse("https://www.naturalstattrick.com/teamtable.php?fromseason=20242025&thruseason=20242025&sit=3v3").unwrap();
        assert_eq!(saved_file_name(&odd_state), None);
        let traversal = Url::parse("https://www.naturalstattrick.com/teamtable.php?fromseason=..%2F..&thruseason=..%2F..&sit=all").unwrap();
        assert_eq!(saved_file_name(&traversal), None);
        let game = Url::parse("https://www.naturalstattrick.com/game.php?fromseason=20242025&thruseason=20242025&sit=all").unwrap();
        assert_eq!(saved_file_name(&game), None);
    }

    #[test]
    fn joins_individual_and_on_ice_tables() {
        let records = parse_players(INDIVIDUAL, ON_ICE, Situation::FiveOnFive).unwrap();
        // The link-less row is skipped, and every record has on-ice data.
        assert_eq!(records.len(), 3);
        let mcdavid = &records[0];
        assert_eq!(mcdavid.player.id, PlayerId(8_478_402));
        assert_eq!(mcdavid.player.name, "Connor McDavid");
        assert_eq!(mcdavid.situation, Situation::FiveOnFive);
        let s = &mcdavid.stats;
        assert_eq!(s.games_played, 67);
        assert!((s.toi_seconds - 1175.4 * 60.0).abs() < 1e-6);
        assert_eq!(
            (s.goals, s.primary_assists, s.secondary_assists, s.ixg),
            (18.0, 28.0, 12.0, 14.21)
        );
        assert_eq!(
            (s.cf, s.ca, s.xgf, s.xga, s.hdcf),
            (1300.0, 1000.0, 70.5, 45.2, 260.0)
        );
        assert_eq!((s.oz_starts, s.dz_starts), (260.0, 110.0));
        assert_eq!(s.off_ice, None);
    }

    #[test]
    fn handles_traded_players_multi_positions_and_dashes() {
        let records = parse_players(INDIVIDUAL, ON_ICE, Situation::FiveOnFive).unwrap();
        let traded = records
            .iter()
            .find(|r| r.player.id == PlayerId(8_475_000))
            .unwrap();
        assert_eq!(traded.player.team.as_str(), "TBL");
        assert_eq!(traded.player.position, Position::LeftWing);
        let makar = records
            .iter()
            .find(|r| r.player.id == PlayerId(8_480_069))
            .unwrap();
        assert_eq!(
            (makar.stats.faceoffs_won, makar.stats.faceoffs_lost),
            (0.0, 0.0)
        );
    }

    #[test]
    fn drops_players_missing_from_on_ice_table() {
        let trimmed = ON_ICE.replace("playerid=8480069", "playerid=1");
        let records = parse_players(INDIVIDUAL, &trimmed, Situation::FiveOnFive).unwrap();
        assert!(records.iter().all(|r| r.player.id != PlayerId(8_480_069)));
    }

    #[test]
    fn parses_team_table_by_full_name() {
        let teams = parse_teams(TEAMS, Situation::FiveOnFive).unwrap();
        let codes: Vec<&str> = teams.iter().map(|t| t.team.as_str()).collect();
        assert_eq!(codes, vec!["EDM", "MTL", "UTA"]);
        assert_eq!(teams[0].stats.toi_seconds, 4118.4 * 60.0);
        assert_eq!((teams[0].stats.xgf, teams[0].stats.xga), (189.29, 157.89));
    }

    #[test]
    fn explains_pages_without_the_expected_table() {
        let blocked = "<html><head><title>Attention Required! | Cloudflare</title></head><body></body></html>";
        let err = parse_teams(blocked, Situation::All)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("Cloudflare") && err.contains("`teams` table"),
            "{err}"
        );
    }

    #[test]
    fn empty_tables_are_an_error_not_an_empty_season() {
        let empty =
            "<table id=\"players\"><thead><tr><th>Player</th></tr></thead><tbody></tbody></table>";
        assert!(parse_players(empty, empty, Situation::All).is_err());
    }
}
