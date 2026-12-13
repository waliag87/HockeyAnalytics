use super::{Category, MetricDef, Polarity, Unit, metric_enum, per60, ratio_pct, share};
use crate::{Standings, TeamStats};

metric_enum! {
    /// Every number that can be charted for a team.
    TeamMetric {
        GamesPlayed => "gp",
        Points => "points",
        PointPct => "point_pct",
        GoalsForPer60 => "gf_per60",
        GoalsAgainstPer60 => "ga_per60",
        GfPct => "gf_pct",
        XgfPer60 => "xgf_per60",
        XgaPer60 => "xga_per60",
        XgfPct => "xgf_pct",
        CfPer60 => "cf_per60",
        CaPer60 => "ca_per60",
        CfPct => "cf_pct",
        SfPct => "sf_pct",
        HdcfPct => "hdcf_pct",
        ShootingPct => "sh_pct",
        SavePct => "sv_pct",
        Pdo => "pdo",
        GoalsAboveExpected => "goals_above_expected",
        GoalsSavedAboveExpected => "gsax",
    }
}

#[allow(clippy::too_many_arguments)]
const fn d(
    id: &'static str,
    label: &'static str,
    short_label: &'static str,
    description: &'static str,
    category: Category,
    unit: Unit,
    polarity: Polarity,
    precision: u8,
) -> MetricDef {
    MetricDef {
        id,
        label,
        short_label,
        description,
        category,
        unit,
        polarity,
        precision,
    }
}

/// Everything a team metric may be computed from.
#[derive(Debug, Clone, Copy)]
pub struct TeamInputs<'a> {
    pub stats: &'a TeamStats,
    pub standings: Option<&'a Standings>,
}

impl TeamMetric {
    #[allow(clippy::too_many_lines)]
    pub const fn def(self) -> MetricDef {
        use Category as C;
        use Polarity::{HigherIsBetter as Hi, LowerIsBetter as Lo, Neutral as N};
        use Unit::{Count, Per60, Percent};
        let id = self.id();
        match self {
            Self::GamesPlayed => d(
                id,
                "Games played",
                "GP",
                "Games played.",
                C::Usage,
                Count,
                N,
                0,
            ),
            Self::Points => d(
                id,
                "Standings points",
                "PTS",
                "Points in the standings. The same in every situation.",
                C::Results,
                Count,
                Hi,
                0,
            ),
            Self::PointPct => d(
                id,
                "Points percentage",
                "P%",
                "Share of available standings points earned.",
                C::Results,
                Percent,
                Hi,
                1,
            ),
            Self::GoalsForPer60 => d(
                id,
                "Goals for per 60",
                "GF/60",
                "Goals scored per 60 minutes.",
                C::Results,
                Per60,
                Hi,
                2,
            ),
            Self::GoalsAgainstPer60 => d(
                id,
                "Goals against per 60",
                "GA/60",
                "Goals allowed per 60 minutes.",
                C::Results,
                Per60,
                Lo,
                2,
            ),
            Self::GfPct => d(
                id,
                "Goal share",
                "GF%",
                "Share of all goals scored by the team.",
                C::Results,
                Percent,
                Hi,
                1,
            ),
            Self::XgfPer60 => d(
                id,
                "Expected goals for per 60",
                "xGF/60",
                "Quality-weighted chances created per 60 minutes.",
                C::ExpectedGoals,
                Per60,
                Hi,
                2,
            ),
            Self::XgaPer60 => d(
                id,
                "Expected goals against per 60",
                "xGA/60",
                "Quality-weighted chances allowed per 60 minutes. Lower is better.",
                C::ExpectedGoals,
                Per60,
                Lo,
                2,
            ),
            Self::XgfPct => d(
                id,
                "Expected goal share",
                "xGF%",
                "Share of all expected goals created by the team.",
                C::ExpectedGoals,
                Percent,
                Hi,
                1,
            ),
            Self::CfPer60 => d(
                id,
                "Shot attempts for per 60",
                "CF/60",
                "Shot attempts taken per 60 minutes.",
                C::ShotShare,
                Per60,
                Hi,
                1,
            ),
            Self::CaPer60 => d(
                id,
                "Shot attempts against per 60",
                "CA/60",
                "Shot attempts allowed per 60 minutes.",
                C::ShotShare,
                Per60,
                Lo,
                1,
            ),
            Self::CfPct => d(
                id,
                "Shot attempt share",
                "CF%",
                "Share of all shot attempts taken by the team (Corsi).",
                C::ShotShare,
                Percent,
                Hi,
                1,
            ),
            Self::SfPct => d(
                id,
                "Shots on goal share",
                "SF%",
                "Share of all shots on goal taken by the team.",
                C::ShotShare,
                Percent,
                Hi,
                1,
            ),
            Self::HdcfPct => d(
                id,
                "High-danger shot share",
                "HDCF%",
                "Share of high-danger shots taken by the team. Definitions of high danger vary by source.",
                C::ShotShare,
                Percent,
                Hi,
                1,
            ),
            Self::ShootingPct => d(
                id,
                "Shooting percentage",
                "Sh%",
                "Goals divided by shots on goal.",
                C::Shooting,
                Percent,
                Hi,
                1,
            ),
            Self::SavePct => d(
                id,
                "Save percentage",
                "Sv%",
                "Saves divided by shots on goal against.",
                C::Goaltending,
                Percent,
                Hi,
                1,
            ),
            Self::Pdo => d(
                id,
                "PDO",
                "PDO",
                "Shooting plus save percentage. Tends toward 100, so extremes often signal luck.",
                C::Results,
                Percent,
                N,
                1,
            ),
            Self::GoalsAboveExpected => d(
                id,
                "Goals above expected",
                "GAx",
                "Goals scored minus expected goals. Finishing talent, or luck.",
                C::Shooting,
                Count,
                Hi,
                1,
            ),
            Self::GoalsSavedAboveExpected => d(
                id,
                "Goals saved above expected",
                "GSAx",
                "Expected goals against minus goals allowed. Goaltending, or luck.",
                C::Goaltending,
                Count,
                Hi,
                1,
            ),
        }
    }

    pub fn compute(self, input: TeamInputs<'_>) -> Option<f64> {
        let s = input.stats;
        let toi = s.toi_seconds;
        match self {
            Self::GamesPlayed => Some(f64::from(s.games_played)),
            Self::Points => input.standings.map(|st| f64::from(st.points)),
            Self::PointPct => input.standings.and_then(Standings::point_pct),
            Self::GoalsForPer60 => per60(s.gf, toi),
            Self::GoalsAgainstPer60 => per60(s.ga, toi),
            Self::GfPct => share(s.gf, s.ga),
            Self::XgfPer60 => per60(s.xgf, toi),
            Self::XgaPer60 => per60(s.xga, toi),
            Self::XgfPct => share(s.xgf, s.xga),
            Self::CfPer60 => per60(s.cf, toi),
            Self::CaPer60 => per60(s.ca, toi),
            Self::CfPct => share(s.cf, s.ca),
            Self::SfPct => share(s.sf, s.sa),
            Self::HdcfPct => share(s.hdcf, s.hdca),
            Self::ShootingPct => ratio_pct(s.gf, s.sf),
            Self::SavePct => ratio_pct(s.sa - s.ga, s.sa),
            Self::Pdo => Some(ratio_pct(s.gf, s.sf)? + ratio_pct(s.sa - s.ga, s.sa)?),
            Self::GoalsAboveExpected => Some(s.gf - s.xgf),
            Self::GoalsSavedAboveExpected => Some(s.xga - s.ga),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_team_metrics() {
        let stats = TeamStats {
            games_played: 82,
            toi_seconds: 82.0 * 3600.0,
            gf: 246.0,
            ga: 205.0,
            xgf: 230.0,
            xga: 210.0,
            cf: 5000.0,
            ca: 4500.0,
            sf: 2500.0,
            sa: 2300.0,
            hdcf: 800.0,
            hdca: 700.0,
        };
        let standings = Standings {
            games_played: 82,
            wins: 50,
            losses: 25,
            ot_losses: 7,
            points: 107,
        };
        let input = TeamInputs {
            stats: &stats,
            standings: Some(&standings),
        };
        let get = |m: TeamMetric| m.compute(input).unwrap();
        assert!((get(TeamMetric::GoalsForPer60) - 3.0).abs() < 1e-9);
        assert!((get(TeamMetric::PointPct) - 107.0 / 164.0 * 100.0).abs() < 1e-9);
        assert!((get(TeamMetric::GoalsSavedAboveExpected) - 5.0).abs() < 1e-9);
        assert!((get(TeamMetric::GoalsAboveExpected) - 16.0).abs() < 1e-9);
        assert!((get(TeamMetric::SavePct) - (2095.0 / 2300.0 * 100.0)).abs() < 1e-9);
        assert_eq!(get(TeamMetric::Points), 107.0);
    }

    #[test]
    fn standings_metrics_are_absent_without_standings() {
        let stats = TeamStats::default();
        let input = TeamInputs {
            stats: &stats,
            standings: None,
        };
        assert_eq!(TeamMetric::Points.compute(input), None);
        assert_eq!(TeamMetric::PointPct.compute(input), None);
        assert_eq!(TeamMetric::XgfPct.compute(input), None);
    }
}
