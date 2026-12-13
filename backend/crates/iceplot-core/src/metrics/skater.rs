use super::{Category, MetricDef, Polarity, Unit, metric_enum, per60, ratio_pct, share};
use crate::SkaterStats;

metric_enum! {
    /// Every number that can be charted for a skater.
    SkaterMetric {
        GamesPlayed => "gp",
        TimeOnIce => "toi",
        TimeOnIcePerGame => "toi_per_gp",
        OffensiveZoneStartPct => "oz_start_pct",
        Goals => "goals",
        Assists => "assists",
        Points => "points",
        GoalsPer60 => "goals_per60",
        PrimaryAssistsPer60 => "primary_assists_per60",
        AssistsPer60 => "assists_per60",
        PointsPer60 => "points_per60",
        PrimaryPointsPer60 => "primary_points_per60",
        ShotsPer60 => "shots_per60",
        ShotAttemptsPer60 => "shot_attempts_per60",
        IxgPer60 => "ixg_per60",
        ShootingPct => "shooting_pct",
        GoalsAboveExpected => "goals_above_expected",
        GoalsAboveExpectedPer60 => "goals_above_expected_per60",
        CfPct => "cf_pct",
        CfPer60 => "cf_per60",
        CaPer60 => "ca_per60",
        RelCfPct => "rel_cf_pct",
        XgfPct => "xgf_pct",
        XgfPer60 => "xgf_per60",
        XgaPer60 => "xga_per60",
        RelXgfPct => "rel_xgf_pct",
        GfPct => "gf_pct",
        GfPer60 => "gf_per60",
        GaPer60 => "ga_per60",
        HdcfPct => "hdcf_pct",
        OnIceShootingPct => "on_ice_sh_pct",
        OnIceSavePct => "on_ice_sv_pct",
        Pdo => "pdo",
        HitsPer60 => "hits_per60",
        BlocksPer60 => "blocks_per60",
        TakeawaysPer60 => "takeaways_per60",
        GiveawaysPer60 => "giveaways_per60",
        PenaltyDifferentialPer60 => "penalty_diff_per60",
        FaceoffPct => "faceoff_pct",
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

impl SkaterMetric {
    /// Metrics shown on a player card when the user has not chosen their own.
    pub const CARD_DEFAULT: &'static [Self] = &[
        Self::TimeOnIcePerGame,
        Self::GoalsPer60,
        Self::PrimaryAssistsPer60,
        Self::IxgPer60,
        Self::GoalsAboveExpectedPer60,
        Self::XgfPer60,
        Self::XgaPer60,
        Self::RelXgfPct,
        Self::CfPct,
        Self::TakeawaysPer60,
        Self::PenaltyDifferentialPer60,
    ];

    #[allow(clippy::too_many_lines)]
    pub const fn def(self) -> MetricDef {
        use Category as C;
        use Polarity::{HigherIsBetter as Hi, LowerIsBetter as Lo, Neutral as N};
        use Unit::{Count, Minutes, Per60, Percent};
        let id = self.id();
        match self {
            Self::GamesPlayed => d(
                id,
                "Games played",
                "GP",
                "Games in which the skater recorded ice time in this situation.",
                C::Usage,
                Count,
                N,
                0,
            ),
            Self::TimeOnIce => d(
                id,
                "Time on ice",
                "TOI",
                "Total minutes played in this situation.",
                C::Usage,
                Minutes,
                N,
                0,
            ),
            Self::TimeOnIcePerGame => d(
                id,
                "Time on ice per game",
                "TOI/GP",
                "Average minutes per game in this situation. A proxy for how much the coach trusts the player.",
                C::Usage,
                Minutes,
                Hi,
                1,
            ),
            Self::OffensiveZoneStartPct => d(
                id,
                "Offensive-zone start share",
                "OZS%",
                "Share of the skater's offensive- and defensive-zone shift starts that began in the offensive zone. Context for their on-ice results.",
                C::Usage,
                Percent,
                N,
                1,
            ),
            Self::Goals => d(id, "Goals", "G", "Goals scored.", C::Scoring, Count, Hi, 0),
            Self::Assists => d(
                id,
                "Assists",
                "A",
                "Primary and secondary assists.",
                C::Scoring,
                Count,
                Hi,
                0,
            ),
            Self::Points => d(
                id,
                "Points",
                "P",
                "Goals plus assists.",
                C::Scoring,
                Count,
                Hi,
                0,
            ),
            Self::GoalsPer60 => d(
                id,
                "Goals per 60",
                "G/60",
                "Goals per 60 minutes of ice time.",
                C::Scoring,
                Per60,
                Hi,
                2,
            ),
            Self::PrimaryAssistsPer60 => d(
                id,
                "First assists per 60",
                "A1/60",
                "Primary assists per 60 minutes. Less noisy than all assists as a measure of playmaking.",
                C::Scoring,
                Per60,
                Hi,
                2,
            ),
            Self::AssistsPer60 => d(
                id,
                "Assists per 60",
                "A/60",
                "All assists per 60 minutes.",
                C::Scoring,
                Per60,
                Hi,
                2,
            ),
            Self::PointsPer60 => d(
                id,
                "Points per 60",
                "P/60",
                "Points per 60 minutes.",
                C::Scoring,
                Per60,
                Hi,
                2,
            ),
            Self::PrimaryPointsPer60 => d(
                id,
                "Primary points per 60",
                "P1/60",
                "Goals plus first assists per 60 minutes.",
                C::Scoring,
                Per60,
                Hi,
                2,
            ),
            Self::ShotsPer60 => d(
                id,
                "Shots on goal per 60",
                "SOG/60",
                "Shots that reached the goalie or went in, per 60 minutes.",
                C::Shooting,
                Per60,
                Hi,
                2,
            ),
            Self::ShotAttemptsPer60 => d(
                id,
                "Shot attempts per 60",
                "iCF/60",
                "All shot attempts (on goal, missed and blocked) per 60 minutes.",
                C::Shooting,
                Per60,
                Hi,
                2,
            ),
            Self::IxgPer60 => d(
                id,
                "Individual expected goals per 60",
                "ixG/60",
                "The scoring chance quality of the skater's own shots, per 60 minutes.",
                C::Shooting,
                Per60,
                Hi,
                2,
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
            Self::GoalsAboveExpected => d(
                id,
                "Goals above expected",
                "GAx",
                "Goals minus individual expected goals. Positive means the skater finished better than their chances suggest.",
                C::Shooting,
                Count,
                Hi,
                1,
            ),
            Self::GoalsAboveExpectedPer60 => d(
                id,
                "Finishing (goals above expected per 60)",
                "GAx/60",
                "Goals minus individual expected goals, per 60 minutes.",
                C::Shooting,
                Per60,
                Hi,
                2,
            ),
            Self::CfPct => d(
                id,
                "Shot attempt share",
                "CF%",
                "Share of all shot attempts taken by the skater's team while they were on the ice (Corsi).",
                C::ShotShare,
                Percent,
                Hi,
                1,
            ),
            Self::CfPer60 => d(
                id,
                "Shot attempts for per 60",
                "CF/60",
                "Team shot attempts per 60 minutes while the skater was on the ice.",
                C::ShotShare,
                Per60,
                Hi,
                1,
            ),
            Self::CaPer60 => d(
                id,
                "Shot attempts against per 60",
                "CA/60",
                "Opponent shot attempts per 60 minutes while the skater was on the ice.",
                C::ShotShare,
                Per60,
                Lo,
                1,
            ),
            Self::RelCfPct => d(
                id,
                "Relative shot attempt share",
                "Rel CF%",
                "On-ice shot attempt share minus the team's share with the skater on the bench.",
                C::ShotShare,
                Percent,
                Hi,
                1,
            ),
            Self::XgfPct => d(
                id,
                "Expected goal share",
                "xGF%",
                "Share of expected goals created by the skater's team while they were on the ice.",
                C::ExpectedGoals,
                Percent,
                Hi,
                1,
            ),
            Self::XgfPer60 => d(
                id,
                "Expected goals for per 60",
                "xGF/60",
                "Team expected goals per 60 minutes with the skater on the ice. Offensive impact.",
                C::ExpectedGoals,
                Per60,
                Hi,
                2,
            ),
            Self::XgaPer60 => d(
                id,
                "Expected goals against per 60",
                "xGA/60",
                "Opponent expected goals per 60 minutes with the skater on the ice. Defensive impact: lower is better.",
                C::ExpectedGoals,
                Per60,
                Lo,
                2,
            ),
            Self::RelXgfPct => d(
                id,
                "Relative expected goal share",
                "Rel xGF%",
                "On-ice expected goal share minus the team's share with the skater on the bench.",
                C::ExpectedGoals,
                Percent,
                Hi,
                1,
            ),
            Self::GfPct => d(
                id,
                "Goal share",
                "GF%",
                "Share of goals scored by the skater's team while they were on the ice.",
                C::Results,
                Percent,
                Hi,
                1,
            ),
            Self::GfPer60 => d(
                id,
                "Goals for per 60",
                "GF/60",
                "Team goals per 60 minutes with the skater on the ice.",
                C::Results,
                Per60,
                Hi,
                2,
            ),
            Self::GaPer60 => d(
                id,
                "Goals against per 60",
                "GA/60",
                "Opponent goals per 60 minutes with the skater on the ice.",
                C::Results,
                Per60,
                Lo,
                2,
            ),
            Self::HdcfPct => d(
                id,
                "High-danger shot share",
                "HDCF%",
                "Share of high-danger shots taken by the skater's team while they were on the ice. Definitions of high danger vary by source.",
                C::ShotShare,
                Percent,
                Hi,
                1,
            ),
            Self::OnIceShootingPct => d(
                id,
                "On-ice shooting percentage",
                "oiSh%",
                "Team shooting percentage with the skater on the ice.",
                C::Results,
                Percent,
                N,
                1,
            ),
            Self::OnIceSavePct => d(
                id,
                "On-ice save percentage",
                "oiSv%",
                "Team save percentage with the skater on the ice.",
                C::Results,
                Percent,
                N,
                1,
            ),
            Self::Pdo => d(
                id,
                "PDO",
                "PDO",
                "On-ice shooting plus save percentage. Tends toward 100 over time, so extremes usually signal luck.",
                C::Results,
                Percent,
                N,
                1,
            ),
            Self::HitsPer60 => d(
                id,
                "Hits per 60",
                "Hits/60",
                "Hits credited per 60 minutes.",
                C::Physical,
                Per60,
                N,
                2,
            ),
            Self::BlocksPer60 => d(
                id,
                "Blocked shots per 60",
                "Blk/60",
                "Opponent shots blocked per 60 minutes.",
                C::Defense,
                Per60,
                N,
                2,
            ),
            Self::TakeawaysPer60 => d(
                id,
                "Takeaways per 60",
                "TkA/60",
                "Takeaways per 60 minutes. Arena scorers vary, so compare with care.",
                C::Defense,
                Per60,
                Hi,
                2,
            ),
            Self::GiveawaysPer60 => d(
                id,
                "Giveaways per 60",
                "GvA/60",
                "Giveaways per 60 minutes. Puck-heavy players record more. Arena scorers vary.",
                C::Physical,
                Per60,
                Lo,
                2,
            ),
            Self::PenaltyDifferentialPer60 => d(
                id,
                "Penalty differential per 60",
                "PenD/60",
                "Penalties drawn minus penalties taken, per 60 minutes.",
                C::Physical,
                Per60,
                Hi,
                2,
            ),
            Self::FaceoffPct => d(
                id,
                "Faceoff win percentage",
                "FO%",
                "Faceoffs won divided by faceoffs taken. Only shown for skaters who took at least one faceoff.",
                C::Physical,
                Percent,
                Hi,
                1,
            ),
        }
    }

    /// Computes this metric from a season stat line. `None` means "not defined"
    /// (for example a percentage with an empty denominator), never zero.
    pub fn compute(self, s: &SkaterStats) -> Option<f64> {
        let toi = s.toi_seconds;
        let assists = s.primary_assists + s.secondary_assists;
        match self {
            Self::GamesPlayed => Some(f64::from(s.games_played)),
            Self::TimeOnIce => Some(toi / 60.0),
            Self::TimeOnIcePerGame => {
                (s.games_played > 0).then(|| toi / 60.0 / f64::from(s.games_played))
            }
            Self::OffensiveZoneStartPct => share(s.oz_starts, s.dz_starts),
            Self::Goals => Some(s.goals),
            Self::Assists => Some(assists),
            Self::Points => Some(s.goals + assists),
            Self::GoalsPer60 => per60(s.goals, toi),
            Self::PrimaryAssistsPer60 => per60(s.primary_assists, toi),
            Self::AssistsPer60 => per60(assists, toi),
            Self::PointsPer60 => per60(s.goals + assists, toi),
            Self::PrimaryPointsPer60 => per60(s.goals + s.primary_assists, toi),
            Self::ShotsPer60 => per60(s.shots_on_goal, toi),
            Self::ShotAttemptsPer60 => per60(s.shot_attempts, toi),
            Self::IxgPer60 => per60(s.ixg, toi),
            Self::ShootingPct => ratio_pct(s.goals, s.shots_on_goal),
            Self::GoalsAboveExpected => Some(s.goals - s.ixg),
            Self::GoalsAboveExpectedPer60 => per60(s.goals - s.ixg, toi),
            Self::CfPct => share(s.cf, s.ca),
            Self::CfPer60 => per60(s.cf, toi),
            Self::CaPer60 => per60(s.ca, toi),
            Self::RelCfPct => {
                let off = s.off_ice?;
                Some(share(s.cf, s.ca)? - share(off.cf, off.ca)?)
            }
            Self::XgfPct => share(s.xgf, s.xga),
            Self::XgfPer60 => per60(s.xgf, toi),
            Self::XgaPer60 => per60(s.xga, toi),
            Self::RelXgfPct => {
                let off = s.off_ice?;
                Some(share(s.xgf, s.xga)? - share(off.xgf, off.xga)?)
            }
            Self::GfPct => share(s.gf, s.ga),
            Self::GfPer60 => per60(s.gf, toi),
            Self::GaPer60 => per60(s.ga, toi),
            Self::HdcfPct => share(s.hdcf, s.hdca),
            Self::OnIceShootingPct => ratio_pct(s.gf, s.sf),
            Self::OnIceSavePct => ratio_pct(s.sa - s.ga, s.sa),
            Self::Pdo => Some(ratio_pct(s.gf, s.sf)? + ratio_pct(s.sa - s.ga, s.sa)?),
            Self::HitsPer60 => per60(s.hits, toi),
            Self::BlocksPer60 => per60(s.blocks, toi),
            Self::TakeawaysPer60 => per60(s.takeaways, toi),
            Self::GiveawaysPer60 => per60(s.giveaways, toi),
            Self::PenaltyDifferentialPer60 => per60(s.penalties_drawn - s.penalties_taken, toi),
            Self::FaceoffPct => ratio_pct(s.faceoffs_won, s.faceoffs_won + s.faceoffs_lost),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OffIce;

    fn line() -> SkaterStats {
        SkaterStats {
            games_played: 10,
            toi_seconds: 36_000.0, // 600 minutes
            goals: 5.0,
            primary_assists: 4.0,
            secondary_assists: 2.0,
            shots_on_goal: 50.0,
            shot_attempts: 100.0,
            ixg: 4.0,
            penalties_taken: 2.0,
            penalties_drawn: 5.0,
            faceoffs_won: 30.0,
            faceoffs_lost: 10.0,
            cf: 600.0,
            ca: 400.0,
            sf: 300.0,
            sa: 200.0,
            gf: 30.0,
            ga: 10.0,
            xgf: 25.0,
            xga: 15.0,
            oz_starts: 60.0,
            dz_starts: 40.0,
            off_ice: Some(OffIce {
                cf: 500.0,
                ca: 500.0,
                xgf: 20.0,
                xga: 20.0,
            }),
            ..SkaterStats::default()
        }
    }

    fn approx(metric: SkaterMetric, expected: f64) {
        let got = metric
            .compute(&line())
            .unwrap_or_else(|| panic!("{metric} undefined"));
        assert!(
            (got - expected).abs() < 1e-9,
            "{metric}: expected {expected}, got {got}"
        );
    }

    #[test]
    fn computes_counting_and_rate_metrics() {
        approx(SkaterMetric::GamesPlayed, 10.0);
        approx(SkaterMetric::TimeOnIce, 600.0);
        approx(SkaterMetric::TimeOnIcePerGame, 60.0);
        approx(SkaterMetric::Points, 11.0);
        approx(SkaterMetric::Assists, 6.0);
        approx(SkaterMetric::GoalsPer60, 0.5);
        approx(SkaterMetric::PointsPer60, 1.1);
        approx(SkaterMetric::PrimaryPointsPer60, 0.9);
        approx(SkaterMetric::IxgPer60, 0.4);
        approx(SkaterMetric::GoalsAboveExpected, 1.0);
        approx(SkaterMetric::GoalsAboveExpectedPer60, 0.1);
        approx(SkaterMetric::PenaltyDifferentialPer60, 0.3);
    }

    #[test]
    fn computes_shares_and_percentages() {
        approx(SkaterMetric::ShootingPct, 10.0);
        approx(SkaterMetric::CfPct, 60.0);
        approx(SkaterMetric::XgfPct, 62.5);
        approx(SkaterMetric::RelXgfPct, 12.5);
        approx(SkaterMetric::RelCfPct, 10.0);
        approx(SkaterMetric::GfPct, 75.0);
        approx(SkaterMetric::OnIceShootingPct, 10.0);
        approx(SkaterMetric::OnIceSavePct, 95.0);
        approx(SkaterMetric::Pdo, 105.0);
        approx(SkaterMetric::FaceoffPct, 75.0);
        approx(SkaterMetric::OffensiveZoneStartPct, 60.0);
    }

    #[test]
    fn undefined_values_are_none_not_zero() {
        let empty = SkaterStats::default();
        for metric in [
            SkaterMetric::GoalsPer60,
            SkaterMetric::CfPct,
            SkaterMetric::FaceoffPct,
            SkaterMetric::TimeOnIcePerGame,
            SkaterMetric::Pdo,
            SkaterMetric::RelXgfPct,
        ] {
            assert_eq!(metric.compute(&empty), None, "{metric}");
        }
        assert_eq!(SkaterMetric::Goals.compute(&empty), Some(0.0));
    }

    #[test]
    fn relative_metrics_need_off_ice_data() {
        let without = SkaterStats {
            off_ice: None,
            ..line()
        };
        assert_eq!(SkaterMetric::RelXgfPct.compute(&without), None);
        assert_eq!(SkaterMetric::RelCfPct.compute(&without), None);
    }
}
