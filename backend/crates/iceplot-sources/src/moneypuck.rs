//! MoneyPuck season summary CSVs.
//!
//! MoneyPuck publishes one CSV per season for skaters and for teams, with a row per
//! situation (`all`, `5on5`, `5on4`, `4on5`, `other`). We keep the first four.
//! Data is free for non-commercial use with attribution to MoneyPuck.com.

use iceplot_core::{
    OffIce, PlayerId, PlayerInfo, Season, Situation, SkaterRecord, SkaterStats, SourceAttribution,
    TeamCode, TeamRecord, TeamStats,
};
use url::Url;

use crate::SourceError;
use crate::table::{RowRef, Table, TableError};

pub const NAME: &str = "MoneyPuck";
const BASE: &str = "https://moneypuck.com/moneypuck/playerData/seasonSummary/";

pub fn attribution() -> SourceAttribution {
    SourceAttribution {
        name: "MoneyPuck.com".into(),
        url: "https://moneypuck.com/data.htm".into(),
    }
}

fn season_url(season: Season, file: &str) -> Url {
    // The base is a constant, valid URL; joining a relative path cannot fail.
    Url::parse(BASE)
        .and_then(|base| base.join(&format!("{}/regular/{file}", season.start_year())))
        .unwrap_or_else(|_| unreachable!("constant MoneyPuck URL is valid"))
}

pub fn skaters_url(season: Season) -> Url {
    season_url(season, "skaters.csv")
}

pub fn teams_url(season: Season) -> Url {
    season_url(season, "teams.csv")
}

/// Maps MoneyPuck's situation labels; `other` (3v3, 6v5 …) is dropped.
fn situation(raw: &str) -> Option<Situation> {
    match raw {
        "all" => Some(Situation::All),
        "5on5" => Some(Situation::FiveOnFive),
        "5on4" => Some(Situation::FiveOnFour),
        "4on5" => Some(Situation::FourOnFive),
        _ => None,
    }
}

pub fn parse_skaters(csv: &str) -> Result<Vec<SkaterRecord>, SourceError> {
    parse_skaters_table(&Table::from_csv(csv).map_err(SourceError::table(NAME))?)
        .map_err(SourceError::table(NAME))
}

// One flat column-to-field mapping reads better than several fragmented helpers.
#[allow(clippy::too_many_lines)]
fn parse_skaters_table(table: &Table) -> Result<Vec<SkaterRecord>, TableError> {
    let c = |name: &str| table.col(name);
    let (id, name, team, position, sit) = (
        c("playerId")?,
        c("name")?,
        c("team")?,
        c("position")?,
        c("situation")?,
    );
    let (gp, toi) = (c("games_played")?, c("icetime")?);
    let individual = [
        c("I_F_goals")?,
        c("I_F_primaryAssists")?,
        c("I_F_secondaryAssists")?,
        c("I_F_shotsOnGoal")?,
        c("I_F_shotAttempts")?,
        c("I_F_xGoals")?,
        c("I_F_hits")?,
        c("I_F_takeaways")?,
        c("I_F_giveaways")?,
        c("shotsBlockedByPlayer")?,
        c("penalties")?,
        c("penaltiesDrawn")?,
        c("faceoffsWon")?,
        c("faceoffsLost")?,
    ];
    let on_ice = [
        c("OnIce_F_shotAttempts")?,
        c("OnIce_A_shotAttempts")?,
        c("OnIce_F_shotsOnGoal")?,
        c("OnIce_A_shotsOnGoal")?,
        c("OnIce_F_goals")?,
        c("OnIce_A_goals")?,
        c("OnIce_F_xGoals")?,
        c("OnIce_A_xGoals")?,
        c("OnIce_F_highDangerShots")?,
        c("OnIce_A_highDangerShots")?,
        c("I_F_oZoneShiftStarts")?,
        c("I_F_dZoneShiftStarts")?,
    ];
    let off_ice = [
        c("OffIce_F_shotAttempts")?,
        c("OffIce_A_shotAttempts")?,
        c("OffIce_F_xGoals")?,
        c("OffIce_A_xGoals")?,
    ];

    let mut records = Vec::with_capacity(table.len());
    for row in table.rows() {
        let Some(situation) = situation(row.text(sit)) else {
            continue;
        };
        let read = |cols: &[_]| -> Result<Vec<f64>, TableError> {
            cols.iter().map(|&col| row.f64(col)).collect()
        };
        let [
            g,
            a1,
            a2,
            sog,
            ica,
            ixg,
            hits,
            tk,
            gv,
            blk,
            pen,
            pend,
            fow,
            fol,
        ] = read(&individual)?[..]
        else {
            unreachable!("fixed-size column list")
        };
        let [cf, ca, sf, sa, gf, ga, xgf, xga, hdcf, hdca, ozs, dzs] = read(&on_ice)?[..] else {
            unreachable!("fixed-size column list")
        };
        let [off_cf, off_ca, off_xgf, off_xga] = read(&off_ice)?[..] else {
            unreachable!("fixed-size column list")
        };
        records.push(SkaterRecord {
            player: player_info(&row, id, name, team, position)?,
            situation,
            stats: SkaterStats {
                games_played: row.u32(gp)?,
                toi_seconds: row.f64(toi)?,
                goals: g,
                primary_assists: a1,
                secondary_assists: a2,
                shots_on_goal: sog,
                shot_attempts: ica,
                ixg,
                hits,
                takeaways: tk,
                giveaways: gv,
                blocks: blk,
                penalties_taken: pen,
                penalties_drawn: pend,
                faceoffs_won: fow,
                faceoffs_lost: fol,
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
                off_ice: Some(OffIce {
                    cf: off_cf,
                    ca: off_ca,
                    xgf: off_xgf,
                    xga: off_xga,
                }),
            },
        });
    }
    Ok(records)
}

fn player_info(
    row: &RowRef<'_>,
    id: crate::table::Col,
    name: crate::table::Col,
    team: crate::table::Col,
    position: crate::table::Col,
) -> Result<PlayerInfo, TableError> {
    Ok(PlayerInfo {
        id: PlayerId(row.u32(id)?),
        name: row.text(name).to_owned(),
        team: TeamCode::parse(row.text(team)).map_err(|e| row.invalid(e.to_string()))?,
        position: row
            .text(position)
            .parse()
            .map_err(|e: iceplot_core::DomainError| row.invalid(e.to_string()))?,
    })
}

pub fn parse_teams(csv: &str) -> Result<Vec<TeamRecord>, SourceError> {
    parse_teams_table(&Table::from_csv(csv).map_err(SourceError::table(NAME))?)
        .map_err(SourceError::table(NAME))
}

fn parse_teams_table(table: &Table) -> Result<Vec<TeamRecord>, TableError> {
    let c = |name: &str| table.col(name);
    let (team, sit, gp, toi) = (
        c("team")?,
        c("situation")?,
        c("games_played")?,
        c("iceTime")?,
    );
    let cols = [
        c("goalsFor")?,
        c("goalsAgainst")?,
        c("xGoalsFor")?,
        c("xGoalsAgainst")?,
        c("shotAttemptsFor")?,
        c("shotAttemptsAgainst")?,
        c("shotsOnGoalFor")?,
        c("shotsOnGoalAgainst")?,
        c("highDangerShotsFor")?,
        c("highDangerShotsAgainst")?,
    ];
    let mut records = Vec::with_capacity(table.len());
    for row in table.rows() {
        let Some(situation) = situation(row.text(sit)) else {
            continue;
        };
        let values: Vec<f64> = cols
            .iter()
            .map(|&col| row.f64(col))
            .collect::<Result<_, _>>()?;
        let [gf, ga, xgf, xga, cf, ca, sf, sa, hdcf, hdca] = values[..] else {
            unreachable!("fixed-size column list")
        };
        records.push(TeamRecord {
            team: TeamCode::parse(row.text(team)).map_err(|e| row.invalid(e.to_string()))?,
            situation,
            stats: TeamStats {
                games_played: row.u32(gp)?,
                toi_seconds: row.f64(toi)?,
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
        });
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iceplot_core::{Position, SkaterMetric};
    use pretty_assertions::assert_eq;

    const SKATERS: &str = include_str!("../tests/fixtures/moneypuck_skaters_2024.csv");
    const TEAMS: &str = include_str!("../tests/fixtures/moneypuck_teams_2024.csv");

    #[test]
    fn builds_season_urls() {
        let season = Season::new(2024).unwrap();
        assert_eq!(
            skaters_url(season).as_str(),
            "https://moneypuck.com/moneypuck/playerData/seasonSummary/2024/regular/skaters.csv"
        );
        assert!(
            teams_url(season)
                .as_str()
                .ends_with("/2024/regular/teams.csv")
        );
    }

    #[test]
    fn parses_real_skater_rows_and_drops_other_situation() {
        let records = parse_skaters(SKATERS).unwrap();
        // 3 players × 4 kept situations.
        assert_eq!(records.len(), 12);
        let mcdavid = records
            .iter()
            .find(|r| r.player.id == PlayerId(8_478_402) && r.situation == Situation::All)
            .unwrap();
        assert_eq!(mcdavid.player.name, "Connor McDavid");
        assert_eq!(mcdavid.player.team.as_str(), "EDM");
        assert_eq!(mcdavid.player.position, Position::Center);
        let s = &mcdavid.stats;
        assert_eq!((s.games_played, s.toi_seconds), (67, 88_566.0));
        assert_eq!(
            (s.goals, s.primary_assists, s.secondary_assists),
            (26.0, 50.0, 24.0)
        );
        assert_eq!(SkaterMetric::Points.compute(s), Some(100.0));
        assert_eq!((s.xgf, s.xga, s.ixg), (119.04, 61.73, 26.91));
        assert_eq!(
            (
                s.blocks,
                s.penalties_taken,
                s.penalties_drawn,
                s.faceoffs_won
            ),
            (18.0, 12.0, 23.0, 370.0)
        );
        assert_eq!((s.oz_starts, s.dz_starts), (289.0, 117.0));
        assert_eq!(
            s.off_ice,
            Some(OffIce {
                cf: s.off_ice.unwrap().cf,
                ca: s.off_ice.unwrap().ca,
                xgf: 104.57,
                xga: 123.01
            })
        );
    }

    #[test]
    fn parses_real_team_rows() {
        let records = parse_teams(TEAMS).unwrap();
        assert_eq!(records.len(), 8);
        let edm = records
            .iter()
            .find(|r| r.team.as_str() == "EDM" && r.situation == Situation::FiveOnFive)
            .unwrap();
        assert_eq!(edm.stats.games_played, 82);
        assert_eq!(edm.stats.toi_seconds, 247_104.0);
        assert_eq!(
            (edm.stats.gf, edm.stats.ga, edm.stats.xgf, edm.stats.xga),
            (168.0, 171.0, 189.29, 157.89)
        );
        assert_eq!((edm.stats.cf, edm.stats.hdcf), (4263.0, 176.0));
    }

    #[test]
    fn reports_missing_columns_by_name() {
        let err = parse_skaters("playerId,name\n1,X\n").unwrap_err();
        assert!(err.to_string().contains("missing column `team`"), "{err}");
    }

    #[test]
    fn reports_bad_cells_with_row_context() {
        let mut lines: Vec<String> = SKATERS.lines().map(str::to_owned).collect();
        lines[2] = lines[2].replacen(",TOR,", ",TORONTO,", 1);
        let err = parse_skaters(&lines.join("\n")).unwrap_err();
        assert!(err.to_string().contains("row 2"), "{err}");
    }
}
