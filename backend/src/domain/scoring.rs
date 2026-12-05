//! Offer ranking. Pure functions, unit tested.

/// Rating used for workers who have no ratings yet.
pub const DEFAULT_PCT_POSITIVE: f64 = 80.0;

/// `% positive = up / (up + down) * 100`, rounded to 0.1. `None` when there are no ratings.
pub fn pct_positive(up: i32, down: i32) -> Option<f64> {
    let total = up.max(0) + down.max(0);
    if total == 0 {
        return None;
    }
    Some(round1(f64::from(up.max(0)) / f64::from(total) * 100.0))
}

/// `best_match_score = pct_positive - price / (median_ai_price / 23) - eta_minutes / 2`.
///
/// A worker with no ratings counts as 80 % positive. `median_ai_price` is the middle of the
/// AI estimate's price range; values below 1 are treated as 1 to avoid dividing by zero.
pub fn best_match_score(
    thumbs_up: i32,
    thumbs_down: i32,
    price_pkr: i32,
    median_ai_price: i32,
    eta_minutes: i32,
) -> f64 {
    let pct = pct_positive_raw(thumbs_up, thumbs_down).unwrap_or(DEFAULT_PCT_POSITIVE);
    let median = f64::from(median_ai_price.max(1));
    let score = pct - f64::from(price_pkr) / (median / 23.0) - f64::from(eta_minutes) / 2.0;
    round2(score)
}

/// Index of the highest score (first one wins ties). `None` for an empty list.
pub fn best_index(scores: &[f64]) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, &s) in scores.iter().enumerate() {
        match best {
            Some((_, b)) if s <= b => {}
            _ => best = Some((i, s)),
        }
    }
    best.map(|(i, _)| i)
}

fn pct_positive_raw(up: i32, down: i32) -> Option<f64> {
    let total = up.max(0) + down.max(0);
    (total > 0).then(|| f64::from(up.max(0)) / f64::from(total) * 100.0)
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pct_positive_values() {
        assert_eq!(pct_positive(0, 0), None);
        assert_eq!(pct_positive(10, 0), Some(100.0));
        assert_eq!(pct_positive(0, 4), Some(0.0));
        assert_eq!(pct_positive(3, 1), Some(75.0));
        assert_eq!(pct_positive(2, 1), Some(66.7));
    }

    #[test]
    fn score_formula() {
        // 90% positive, price equal to the median (3500) => price term = 23, eta 30 => 15.
        assert_eq!(best_match_score(9, 1, 3500, 3500, 30), 52.0);
        // Worker without ratings counts as 80.
        assert_eq!(best_match_score(0, 0, 3500, 3500, 30), 42.0);
        // Half the median price => 11.5 points.
        assert_eq!(best_match_score(0, 0, 1750, 3500, 0), 68.5);
    }

    #[test]
    fn cheaper_faster_and_better_rated_rank_higher() {
        let base = best_match_score(8, 2, 3000, 3500, 30);
        assert!(best_match_score(8, 2, 2500, 3500, 30) > base, "cheaper");
        assert!(best_match_score(8, 2, 3000, 3500, 15) > base, "faster");
        assert!(
            best_match_score(10, 0, 3000, 3500, 30) > base,
            "better rated"
        );
    }

    #[test]
    fn zero_median_does_not_panic() {
        let s = best_match_score(1, 0, 500, 0, 10);
        assert!(s.is_finite());
    }

    #[test]
    fn best_index_picks_highest_first_on_tie() {
        assert_eq!(best_index(&[]), None);
        assert_eq!(best_index(&[1.0, 5.0, 3.0]), Some(1));
        assert_eq!(best_index(&[5.0, 5.0]), Some(0));
        assert_eq!(best_index(&[-10.0, -2.0]), Some(1));
    }
}
