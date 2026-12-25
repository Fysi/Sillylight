//! Chances read off a forecast's percentiles.

use sl_core::{NearForecast, Probability, Spread};
use std::ops::RangeInclusive;

/// The chance of a value of `limit` or less. `bounds` is what the quantity can be at all.
///
/// A straight line between the five percentiles. Beyond the outer two it runs on as far again as they are from
/// the median, which on a bell curve leaves 0.5% outside. `None` when the percentiles make no sense, or when they
/// come from one raw model run: that has no spread, so no odds.
pub fn chance_up_to(
    near: &NearForecast,
    spread: &Spread,
    limit: f32,
    bounds: RangeInclusive<f32>,
) -> Option<Probability> {
    let Spread { p10, p25, p50, p75, p90 } = *spread;
    let ordered = [p10, p25, p50, p75, p90].is_sorted_by(|a, b| a <= b);
    let possible = bounds.contains(&p10) && bounds.contains(&p90);
    if !ordered || !possible || (!near.calibrated && p10 >= p90) {
        return None;
    }
    let lowest = (2.0 * p10 - p50).max(*bounds.start());
    let highest = (2.0 * p90 - p50).min(*bounds.end());
    let curve = [(lowest, 0.0), (p10, 0.1), (p25, 0.25), (p50, 0.5), (p75, 0.75), (p90, 0.9), (highest, 1.0)];
    // Equal percentiles stand on top of each other, and the highest of them counts.
    let Some(below) = curve.iter().rfind(|(value, _)| *value <= limit) else {
        return Probability::clamped(0.0);
    };
    let Some(above) = curve.iter().find(|(value, _)| *value > limit) else {
        return Probability::clamped(1.0);
    };
    let share = f64::from((limit - below.0) / (above.0 - below.0));
    Probability::clamped(below.1 + share * (above.1 - below.1))
}
