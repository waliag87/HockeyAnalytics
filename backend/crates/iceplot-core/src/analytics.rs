//! Small, well-tested statistical helpers.

use serde::Serialize;

use crate::Polarity;

/// Percentile rank of `value` within an ascending-sorted `population`, on a 0–100
/// scale, using the mid-rank convention for ties: `(below + ½·equal) / n`.
///
/// The value does not have to be a member of the population. Returns `None` for an
/// empty population or a non-finite value.
pub fn percentile_of(value: f64, sorted_population: &[f64]) -> Option<f64> {
    if sorted_population.is_empty() || !value.is_finite() {
        return None;
    }
    let below = sorted_population.partition_point(|&x| x < value);
    let below_or_equal = sorted_population.partition_point(|&x| x <= value);
    let equal = below_or_equal - below;
    let n = sorted_population.len() as f64;
    Some((below as f64 + 0.5 * equal as f64) / n * 100.0)
}

/// Orients a raw percentile so that higher always means "better" for the metric.
/// Neutral metrics keep their raw orientation (higher value, higher percentile).
pub fn orient(percentile: f64, polarity: Polarity) -> f64 {
    match polarity {
        Polarity::LowerIsBetter => 100.0 - percentile,
        Polarity::HigherIsBetter | Polarity::Neutral => percentile,
    }
}

/// Sorts finite values ascending, dropping NaN and infinities.
pub fn sorted_finite(values: impl IntoIterator<Item = f64>) -> Vec<f64> {
    let mut out: Vec<f64> = values.into_iter().filter(|v| v.is_finite()).collect();
    out.sort_by(f64::total_cmp);
    out
}

/// Descriptive statistics for one metric across a population.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Summary {
    pub count: usize,
    pub mean: f64,
    pub median: f64,
    pub min: f64,
    pub max: f64,
}

impl Summary {
    /// Summarizes an ascending-sorted slice of finite values.
    pub fn from_sorted(sorted: &[f64]) -> Option<Self> {
        let (&min, &max) = (sorted.first()?, sorted.last()?);
        let count = sorted.len();
        let mean = sorted.iter().sum::<f64>() / count as f64;
        let mid = count / 2;
        let median = if count % 2 == 0 {
            f64::midpoint(sorted[mid - 1], sorted[mid])
        } else {
            sorted[mid]
        };
        Some(Self {
            count,
            mean,
            median,
            min,
            max,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn percentile_uses_mid_rank_for_ties() {
        let pop = [1.0, 2.0, 2.0, 3.0];
        assert_eq!(percentile_of(2.0, &pop), Some(50.0));
        assert_eq!(percentile_of(1.0, &pop), Some(12.5));
        assert_eq!(percentile_of(3.0, &pop), Some(87.5));
        assert_eq!(percentile_of(0.0, &pop), Some(0.0));
        assert_eq!(percentile_of(9.0, &pop), Some(100.0));
    }

    #[test]
    fn percentile_rejects_empty_and_non_finite_input() {
        assert_eq!(percentile_of(1.0, &[]), None);
        assert_eq!(percentile_of(f64::NAN, &[1.0]), None);
    }

    #[test]
    fn orientation_flips_only_lower_is_better() {
        assert_eq!(orient(80.0, Polarity::LowerIsBetter), 20.0);
        assert_eq!(orient(80.0, Polarity::HigherIsBetter), 80.0);
        assert_eq!(orient(80.0, Polarity::Neutral), 80.0);
    }

    #[test]
    fn summary_handles_odd_and_even_lengths() {
        let odd = Summary::from_sorted(&[1.0, 2.0, 6.0]).unwrap();
        assert_eq!(
            (odd.median, odd.mean, odd.min, odd.max, odd.count),
            (2.0, 3.0, 1.0, 6.0, 3)
        );
        let even = Summary::from_sorted(&[1.0, 2.0, 4.0, 5.0]).unwrap();
        assert_eq!(even.median, 3.0);
        assert!(Summary::from_sorted(&[]).is_none());
    }

    #[test]
    fn sorted_finite_drops_non_finite_values() {
        assert_eq!(
            sorted_finite([3.0, f64::NAN, 1.0, f64::INFINITY]),
            vec![1.0, 3.0]
        );
    }

    proptest! {
        #[test]
        fn percentile_is_bounded_and_monotonic(
            mut pop in proptest::collection::vec(-1e6f64..1e6, 1..200),
            a in -1e6f64..1e6,
            b in -1e6f64..1e6,
        ) {
            pop.sort_by(f64::total_cmp);
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            let p_lo = percentile_of(lo, &pop).unwrap();
            let p_hi = percentile_of(hi, &pop).unwrap();
            prop_assert!((0.0..=100.0).contains(&p_lo));
            prop_assert!((0.0..=100.0).contains(&p_hi));
            prop_assert!(p_lo <= p_hi);
        }

        #[test]
        fn mean_of_member_percentiles_is_fifty(
            pop in proptest::collection::vec(-1e3f64..1e3, 1..200),
        ) {
            let sorted = sorted_finite(pop.iter().copied());
            let mean = sorted.iter().map(|&v| percentile_of(v, &sorted).unwrap()).sum::<f64>()
                / sorted.len() as f64;
            prop_assert!((mean - 50.0).abs() < 1e-6, "mean percentile was {mean}");
        }
    }
}
