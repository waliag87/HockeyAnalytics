//! Turns public web pages into a [`SeasonSnapshot`].

use std::str::FromStr;

use chrono::{DateTime, Utc};
use iceplot_core::snapshot::{SNAPSHOT_FORMAT, TeamSeason};
use iceplot_core::{
    PlayerInfo, Season, SeasonSnapshot, Situation, SkaterRecord, TeamCode, TeamInfo, TeamRecord,
};

use crate::nst::PlayerTable;
use crate::{Fetch, SourceError, moneypuck, nhl, nst};

/// Which site provides skater and team statistics. Team names and standings always
/// come from the NHL API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    MoneyPuck,
    NaturalStatTrick,
}

impl SourceKind {
    /// The source's id in the statistics database.
    pub const fn id(self) -> &'static str {
        match self {
            Self::MoneyPuck => "moneypuck",
            Self::NaturalStatTrick => "nst",
        }
    }
}

impl FromStr for SourceKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "moneypuck" | "mp" => Ok(Self::MoneyPuck),
            "nst" | "naturalstattrick" => Ok(Self::NaturalStatTrick),
            other => Err(format!(
                "unknown source `{other}` (expected moneypuck or nst)"
            )),
        }
    }
}

/// Downloads and normalizes one season.
///
/// Standings are best-effort: if the NHL API is unavailable the snapshot is still
/// produced, with team names from the built-in directory and no standings metrics.
pub async fn ingest_season<F: Fetch>(
    fetch: &F,
    season: Season,
    source: SourceKind,
    now: DateTime<Utc>,
) -> Result<SeasonSnapshot, SourceError> {
    let (skaters, team_stats, mut sources) = match source {
        SourceKind::MoneyPuck => {
            let skaters = moneypuck::parse_skaters(
                &fetch.fetch_text(&moneypuck::skaters_url(season)).await?,
            )?;
            let teams =
                moneypuck::parse_teams(&fetch.fetch_text(&moneypuck::teams_url(season)).await?)?;
            (skaters, teams, vec![moneypuck::attribution()])
        }
        SourceKind::NaturalStatTrick => {
            let (skaters, teams) = ingest_nst(fetch, season).await?;
            (skaters, teams, vec![nst::attribution()])
        }
    };
    if skaters.is_empty() {
        return Err(SourceError::Empty {
            source_name: "ingest",
            what: format!("skaters in {season}"),
        });
    }

    let mut skaters = skaters;
    let mut codes: Vec<TeamCode> = team_stats.iter().map(|t| t.team).collect();
    codes.sort_unstable();
    codes.dedup();
    restore_names(
        fetch,
        season,
        &codes,
        skaters.iter_mut().map(|s| &mut s.player),
    )
    .await;

    let mut teams = match standings(fetch, season).await {
        Ok(teams) => {
            sources.push(nhl::attribution());
            teams
        }
        Err(error) => {
            tracing::warn!(%error, %season, "standings unavailable; using built-in team names");
            Vec::new()
        }
    };
    // Every team that appears in the stats gets an entry, even without standings.
    for code in team_stats
        .iter()
        .map(|t| t.team)
        .chain(skaters.iter().map(|s| s.player.team))
    {
        if !teams.iter().any(|t| t.info.code == code) {
            teams.push(TeamSeason {
                info: TeamInfo::fallback(code),
                standings: None,
            });
        }
    }
    teams.sort_by(|a, b| a.info.name.cmp(&b.info.name));

    Ok(SeasonSnapshot {
        format: SNAPSHOT_FORMAT,
        season,
        generated_at: now,
        sources,
        teams,
        skaters,
        team_stats,
    })
}

/// Some sources strip diacritics ("Stützle" becomes "Sttzle"). The NHL's club
/// statistics carry the proper spelling, so names are restored from there, team by
/// team. Best effort: any failure keeps the source's spelling.
pub(crate) async fn restore_names<'p, F: Fetch>(
    fetch: &F,
    season: Season,
    codes: &[TeamCode],
    players: impl Iterator<Item = &'p mut PlayerInfo>,
) {
    let mut names = std::collections::HashMap::new();
    for &code in codes {
        match fetch
            .fetch_text(&nhl::club_stats_url(code, season))
            .await
            .map_err(SourceError::from)
            .and_then(|body| nhl::parse_club_names(&body))
        {
            Ok(list) => names.extend(list),
            Err(error) => tracing::warn!(%code, %season, %error, "could not verify player names"),
        }
    }
    for player in players {
        if let Some(name) = names.get(&player.id) {
            if *name != player.name {
                player.name.clone_from(name);
            }
        }
    }
}

pub(crate) async fn standings<F: Fetch>(
    fetch: &F,
    season: Season,
) -> Result<Vec<TeamSeason>, SourceError> {
    let seasons = fetch.fetch_text(&nhl::seasons_url()).await?;
    let end = nhl::parse_standings_end(&seasons, season)?
        .ok_or_else(|| SourceError::format(nhl::NAME, format!("no standings for {season}")))?;
    nhl::parse_standings(&fetch.fetch_text(&nhl::standings_url(end)).await?)
}

async fn ingest_nst<F: Fetch>(
    fetch: &F,
    season: Season,
) -> Result<(Vec<SkaterRecord>, Vec<TeamRecord>), SourceError> {
    let mut skaters = Vec::new();
    let mut teams = Vec::new();
    for situation in Situation::ALL {
        let individual = fetch
            .fetch_text(&nst::players_url(
                season,
                situation,
                PlayerTable::Individual,
            ))
            .await?;
        let on_ice = fetch
            .fetch_text(&nst::players_url(season, situation, PlayerTable::OnIce))
            .await?;
        skaters.extend(nst::parse_players(&individual, &on_ice, situation)?);
        teams.extend(nst::parse_teams(
            &fetch.fetch_text(&nst::teams_url(season, situation)).await?,
            situation,
        )?);
    }
    Ok((skaters, teams))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;
    use crate::FetchError;
    use url::Url;

    /// Serves canned bodies by URL and records what was requested.
    #[derive(Default)]
    struct FakeFetch {
        pages: HashMap<String, String>,
        requested: Mutex<Vec<String>>,
    }

    impl FakeFetch {
        fn with(mut self, url: Url, body: &str) -> Self {
            let url: String = url.into();
            self.pages.insert(url, body.to_owned());
            self
        }
    }

    impl Fetch for FakeFetch {
        fn fetch_text(&self, url: &Url) -> impl Future<Output = Result<String, FetchError>> + Send {
            self.requested.lock().unwrap().push(url.to_string());
            std::future::ready(self.pages.get(url.as_str()).cloned().ok_or_else(|| {
                FetchError::Status {
                    url: url.clone(),
                    status: 404,
                }
            }))
        }
    }

    fn season() -> Season {
        Season::new(2024).unwrap()
    }

    fn moneypuck_fetch() -> FakeFetch {
        FakeFetch::default()
            .with(
                moneypuck::skaters_url(season()),
                include_str!("../tests/fixtures/moneypuck_skaters_2024.csv"),
            )
            .with(
                moneypuck::teams_url(season()),
                include_str!("../tests/fixtures/moneypuck_teams_2024.csv"),
            )
    }

    #[tokio::test]
    async fn builds_a_moneypuck_snapshot_with_standings() {
        let fetch = moneypuck_fetch()
            .with(
                nhl::seasons_url(),
                include_str!("../tests/fixtures/nhl_standings_season.json"),
            )
            .with(
                nhl::standings_url(chrono::NaiveDate::from_ymd_opt(2025, 4, 17).unwrap()),
                include_str!("../tests/fixtures/nhl_standings_2025-04-17.json"),
            );
        let now = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let snap = ingest_season(&fetch, season(), SourceKind::MoneyPuck, now)
            .await
            .unwrap();
        assert_eq!(snap.season, season());
        assert_eq!(snap.generated_at, now);
        assert_eq!(snap.skaters.len(), 12);
        assert_eq!(snap.team_stats.len(), 8);
        let names: Vec<&str> = snap.sources.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["MoneyPuck.com", "NHL.com"]);
        assert!(
            fetch
                .requested
                .lock()
                .unwrap()
                .iter()
                .any(|u| u.contains("club-stats/EDM/20242025"))
        );
        let tor = snap
            .teams
            .iter()
            .find(|t| t.info.code.as_str() == "TOR")
            .unwrap();
        assert_eq!(tor.standings.unwrap().points, 108);
        // COL appears only via Makar; it still gets a directory entry.
        let col = snap
            .teams
            .iter()
            .find(|t| t.info.code.as_str() == "COL")
            .unwrap();
        assert_eq!(col.info.name, "Colorado Avalanche");
        assert!(col.standings.is_none());
    }

    #[tokio::test]
    async fn restores_accents_from_nhl_club_stats() {
        let csv = include_str!("../tests/fixtures/moneypuck_skaters_2024.csv")
            .replace("8478483,2024,Mitch Marner", "8482116,2024,Tim Sttzle");
        let ott = iceplot_core::TeamCode::parse("OTT").unwrap();
        let teams =
            include_str!("../tests/fixtures/moneypuck_teams_2024.csv").replace("TOR", "OTT");
        let fetch = FakeFetch::default()
            .with(moneypuck::skaters_url(season()), &csv)
            .with(moneypuck::teams_url(season()), &teams)
            .with(
                nhl::club_stats_url(ott, season()),
                include_str!("../tests/fixtures/nhl_club_stats_OTT_20242025.json"),
            );
        let snap = ingest_season(&fetch, season(), SourceKind::MoneyPuck, Utc::now())
            .await
            .unwrap();
        let tim = snap
            .skaters
            .iter()
            .find(|r| r.player.id.0 == 8_482_116)
            .unwrap();
        assert_eq!(tim.player.name, "Tim Stützle");
    }

    #[tokio::test]
    async fn survives_missing_standings() {
        let fetch = moneypuck_fetch();
        let snap = ingest_season(&fetch, season(), SourceKind::MoneyPuck, Utc::now())
            .await
            .unwrap();
        assert!(snap.teams.iter().all(|t| t.standings.is_none()));
        assert_eq!(snap.sources.len(), 1);
    }

    #[tokio::test]
    async fn propagates_stat_source_failures() {
        let fetch = FakeFetch::default();
        let err = ingest_season(&fetch, season(), SourceKind::MoneyPuck, Utc::now())
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            SourceError::Fetch(FetchError::Status { status: 404, .. })
        ));
    }

    #[tokio::test]
    async fn ingests_every_situation_from_nst() {
        let mut fetch = FakeFetch::default();
        for situation in Situation::ALL {
            fetch = fetch
                .with(
                    nst::players_url(season(), situation, PlayerTable::Individual),
                    include_str!("../tests/fixtures/nst_players_individual.html"),
                )
                .with(
                    nst::players_url(season(), situation, PlayerTable::OnIce),
                    include_str!("../tests/fixtures/nst_players_on_ice.html"),
                )
                .with(
                    nst::teams_url(season(), situation),
                    include_str!("../tests/fixtures/nst_teams.html"),
                );
        }
        let snap = ingest_season(&fetch, season(), SourceKind::NaturalStatTrick, Utc::now())
            .await
            .unwrap();
        assert_eq!(snap.skaters.len(), 3 * 4);
        assert_eq!(snap.team_stats.len(), 3 * 4);
        assert_eq!(snap.situations().len(), 4);
        assert_eq!(snap.sources[0].name, "Natural Stat Trick");
    }

    #[tokio::test]
    async fn ingests_nst_from_saved_pages_without_contacting_nst() {
        let dir = tempfile::tempdir().unwrap();
        for page in nst::season_pages(season()) {
            let body = if page.file_name.ends_with("teams.html") {
                include_str!("../tests/fixtures/nst_teams.html")
            } else if page.file_name.ends_with("on-ice.html") {
                include_str!("../tests/fixtures/nst_players_on_ice.html")
            } else {
                include_str!("../tests/fixtures/nst_players_individual.html")
            };
            std::fs::write(dir.path().join(&page.file_name), body).unwrap();
        }
        // The fake serves nothing, so any NST request reaching it would fail the ingest.
        let saved = crate::SavedPages::new(dir.path(), FakeFetch::default());
        let snap = ingest_season(&saved, season(), SourceKind::NaturalStatTrick, Utc::now())
            .await
            .unwrap();
        assert_eq!(snap.skaters.len(), 3 * 4);
        assert_eq!(snap.sources[0].name, "Natural Stat Trick");
    }

    #[test]
    fn parses_source_names() {
        assert_eq!(
            "MoneyPuck".parse::<SourceKind>().unwrap(),
            SourceKind::MoneyPuck
        );
        assert_eq!(
            "nst".parse::<SourceKind>().unwrap(),
            SourceKind::NaturalStatTrick
        );
        assert!("espn".parse::<SourceKind>().is_err());
    }
}
