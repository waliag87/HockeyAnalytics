//! Normalized season totals. Every data source is mapped into these shapes, so the
//! metric catalog never needs to know where a number came from.

use serde::{Deserialize, Serialize};

/// Season totals for one skater in one situation. Counts are stored as `f64` because
/// expected-goals values are fractional and a uniform type keeps the metric math simple.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SkaterStats {
    pub games_played: u32,
    pub toi_seconds: f64,

    // Individual
    pub goals: f64,
    pub primary_assists: f64,
    pub secondary_assists: f64,
    pub shots_on_goal: f64,
    pub shot_attempts: f64,
    pub ixg: f64,
    pub hits: f64,
    pub takeaways: f64,
    pub giveaways: f64,
    pub blocks: f64,
    pub penalties_taken: f64,
    pub penalties_drawn: f64,
    pub faceoffs_won: f64,
    pub faceoffs_lost: f64,

    // On-ice (team events while the skater was on the ice)
    pub cf: f64,
    pub ca: f64,
    pub sf: f64,
    pub sa: f64,
    pub gf: f64,
    pub ga: f64,
    pub xgf: f64,
    pub xga: f64,
    pub hdcf: f64,
    pub hdca: f64,

    // Usage
    pub oz_starts: f64,
    pub dz_starts: f64,

    /// Team events while the skater was on the bench. Not every source provides it;
    /// relative metrics are unavailable without it.
    pub off_ice: Option<OffIce>,
}

/// Team events while a skater was off the ice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct OffIce {
    pub cf: f64,
    pub ca: f64,
    pub xgf: f64,
    pub xga: f64,
}

/// Season totals for one team in one situation.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TeamStats {
    pub games_played: u32,
    pub toi_seconds: f64,
    pub gf: f64,
    pub ga: f64,
    pub xgf: f64,
    pub xga: f64,
    pub cf: f64,
    pub ca: f64,
    pub sf: f64,
    pub sa: f64,
    pub hdcf: f64,
    pub hdca: f64,
}

/// A team's place in the standings. Independent of situation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Standings {
    pub games_played: u32,
    pub wins: u32,
    pub losses: u32,
    pub ot_losses: u32,
    pub points: u32,
}

impl Standings {
    /// Share of available points earned, as a percentage.
    pub fn point_pct(&self) -> Option<f64> {
        (self.games_played > 0)
            .then(|| f64::from(self.points) / (2.0 * f64::from(self.games_played)) * 100.0)
    }
}
