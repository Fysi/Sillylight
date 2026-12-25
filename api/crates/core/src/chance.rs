//! Probabilities, what they are probabilities of, and how they may be shown.

use crate::{Error, Result};
use serde::{Deserialize, Serialize};

/// A probability from 0 to 1, for sums. Show people a [`Chance`].
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "f64", into = "f64")]
pub struct Probability(f64);

impl Probability {
    pub fn new(p: f64) -> Result<Self> {
        // `contains` is false for NaN.
        if (0.0..=1.0).contains(&p) {
            Ok(Self(p))
        } else {
            Err(Error::Internal("probability outside 0 to 1"))
        }
    }

    /// Pulls rounding noise back into range. NaN becomes `None`.
    pub fn clamped(p: f64) -> Option<Self> {
        (!p.is_nan()).then(|| Self(p.clamp(0.0, 1.0)))
    }

    pub const fn get(self) -> f64 {
        self.0
    }

    /// The chance that it does not happen.
    #[must_use]
    pub fn complement(self) -> Self {
        Self(1.0 - self.0)
    }
}

impl TryFrom<f64> for Probability {
    type Error = Error;
    fn try_from(p: f64) -> Result<Self> {
        Self::new(p)
    }
}

impl From<Probability> for f64 {
    fn from(p: Probability) -> Self {
        p.0
    }
}

/// A chance as people see it: 5 to 95 in steps of 5. Nothing is ever certain or impossible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Chance(u8);

impl Chance {
    pub const fn percent(self) -> u8 {
        self.0
    }

    /// 80% or more, or 20% or less: a call we can be held to.
    pub const fn is_firm(self) -> bool {
        self.0 >= 80 || self.0 <= 20
    }
}

impl From<Probability> for Chance {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0 to 20 fits")]
    fn from(p: Probability) -> Self {
        Self((((p.0 * 20.0).round() as u8) * 5).clamp(5, 95))
    }
}

impl TryFrom<u8> for Chance {
    type Error = Error;
    fn try_from(percent: u8) -> Result<Self> {
        let fine = (5..=95).contains(&percent) && percent.is_multiple_of(5);
        if fine { Ok(Self(percent)) } else { Err(Error::Internal("chance off its 5% steps")) }
    }
}

impl From<Chance> for u8 {
    fn from(c: Chance) -> Self {
        c.0
    }
}

/// What "rain" means in one number: at least this much, within this many hours.
///
/// Forecasts and observations both carry one, and only equal ones may be compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RainEvent {
    /// Hundredths of a millimetre, so that events can be compared exactly.
    pub min_mm_e2: u16,
    pub period_h: u8,
}

impl RainEvent {
    /// The headline event: 0.2 mm in a clock hour. It is one tip of a UK rain gauge.
    pub const HOURLY: Self = Self::over(1);
    /// Any rain in six hours, for the outlook: 0.5 mm.
    pub const SIX_HOURS: Self = Self { min_mm_e2: 50, period_h: 6 };

    /// 0.2 mm in total over `period_h` hours.
    pub const fn over(period_h: u8) -> Self {
        Self { min_mm_e2: 20, period_h }
    }

    pub fn min_mm(self) -> f64 {
        f64::from(self.min_mm_e2) / 100.0
    }
}

/// The chance of reaching each of several rain totals in one period, as a source publishes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RainOdds {
    pub period_h: u8,
    /// (millimetres, probability of at least that much), smallest amount first.
    curve: Vec<(f32, f32)>,
}

impl RainOdds {
    /// Sorts the curve and refuses one that is empty or has a value that is not a probability.
    pub fn new(period_h: u8, mut curve: Vec<(f32, f32)>) -> Option<Self> {
        let fine = |&(mm, p): &(f32, f32)| mm.is_finite() && mm >= 0.0 && (0.0..=1.0).contains(&p);
        if curve.is_empty() || !curve.iter().all(fine) {
            return None;
        }
        curve.sort_by(|a, b| a.0.total_cmp(&b.0));
        Some(Self { period_h, curve })
    }

    /// The probability of `event`, read off the curve. Between two published amounts it is a straight
    /// line; outside them, or for another period, there is no answer.
    #[allow(clippy::cast_possible_truncation, reason = "amounts are small")]
    pub fn chance_of(&self, event: RainEvent) -> Option<Probability> {
        if event.period_h != self.period_h {
            return None;
        }
        let mm = event.min_mm() as f32;
        let above = self.curve.iter().find(|(at, _)| *at >= mm)?;
        let below = self.curve.iter().rev().find(|(at, _)| *at <= mm)?;
        let share = if above.0 > below.0 { (mm - below.0) / (above.0 - below.0) } else { 0.0 };
        Probability::clamped(f64::from(below.1 + share * (above.1 - below.1)))
    }

    pub fn curve(&self) -> &[(f32, f32)] {
        &self.curve
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn p(v: f64) -> Probability {
        Probability::new(v).unwrap()
    }

    #[test]
    fn nothing_is_ever_certain() {
        let shown: Vec<u8> =
            [0.0, 0.02, 0.074, 0.076, 0.5, 0.93, 0.999, 1.0].map(|v| Chance::from(p(v)).percent()).into();
        assert_eq!(shown, [5, 5, 5, 10, 50, 95, 95, 95]);
    }

    #[test]
    fn a_gauge_tip_is_read_between_the_published_amounts() {
        let odds = RainOdds::new(1, vec![(0.25, 0.4), (0.1, 0.7), (1.0, 0.1)]).unwrap();
        let hourly = odds.chance_of(RainEvent::HOURLY).unwrap().get();
        assert!((hourly - 0.5).abs() < 1e-6, "{hourly}");
        assert_eq!(odds.chance_of(RainEvent::over(3)), None, "another period is another question");
        assert_eq!(odds.chance_of(RainEvent { min_mm_e2: 5, period_h: 1 }), None);
    }

    #[test]
    fn broken_curves_are_refused() {
        for curve in [vec![], vec![(0.1, f32::NAN)], vec![(0.1, 1.2)], vec![(-1.0, 0.5)]] {
            assert_eq!(RainOdds::new(1, curve), None);
        }
    }

    proptest! {
        #[test]
        fn chances_step_in_fives(v in 0.0f64..=1.0) {
            let shown = Chance::from(p(v)).percent();
            prop_assert!(shown % 5 == 0 && (5..=95).contains(&shown));
        }
    }
}
