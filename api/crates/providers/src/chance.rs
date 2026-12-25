use crate::error::ProviderError;

/// Used when the threshold lies outside the 10th to 90th percentile. On 51 and 40 member
/// ensembles at eight UK landmarks the true share there averaged 1 to 5 percent.
pub const TAIL_CHANCE: f64 = 0.03;

const LEVELS: [f64; 5] = [0.10, 0.25, 0.50, 0.75, 0.90];

/// Fewest members that give a chance worth quoting.
const MIN_MEMBERS: usize = 10;

/// "At least this much rain", in tenths of a millimetre as reported.
///
/// WeatherNext 3 rain arrives rounded to 0.1 mm, so many percentiles sit exactly on a round
/// number and a threshold of 0.1 would fall on a tie. The comparison is therefore made half a
/// step below: "at least 0.1 mm reported" means 0.05 mm or more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RainAmount {
    tenths: u16,
}

impl RainAmount {
    /// Half a millimetre in six hours: the product's meaning of "rain" beyond day five.
    pub const HALF_MM: Self = Self { tenths: 5 };

    pub fn tenths_of_mm(tenths: u16) -> Result<Self, ProviderError> {
        if tenths == 0 {
            return Err(ProviderError::BadRequest("rain amount must be above zero"));
        }
        Ok(Self { tenths })
    }

    fn edge_mm(self) -> f64 {
        f64::from(self.tenths) * 0.1 - 0.05
    }
}

/// The 10th, 25th, 50th, 75th and 90th percentiles, finite and in order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantiles([f64; 5]);

impl Quantiles {
    /// `None` if any level is missing, not finite, or out of order.
    pub fn new(levels: [Option<f64>; 5]) -> Option<Self> {
        let [Some(a), Some(b), Some(c), Some(d), Some(e)] = levels else { return None };
        let v = [a, b, c, d, e];
        let ordered = v.iter().zip(v.iter().skip(1)).all(|(x, y)| x <= y);
        (ordered && v.iter().all(|x| x.is_finite())).then_some(Self(v))
    }

    /// Percentiles of a total, assuming wet hours come together. On real ensembles this was
    /// 4 to 8 points out on average for half a millimetre in six hours, and read slightly low.
    /// Treating the hours as independent was 30 points out.
    pub fn total(hours: &[Self]) -> Option<Self> {
        if hours.is_empty() {
            return None;
        }
        let mut sum = [0.0; 5];
        for hour in hours {
            for (s, v) in sum.iter_mut().zip(hour.0) {
                *s += v;
            }
        }
        Self::new(sum.map(Some))
    }

    /// Chance (0 to 1) of at least `amount`, by straight lines between the percentiles.
    pub fn chance_at_least(&self, amount: RainAmount) -> f64 {
        let edge = amount.edge_mm();
        let [lowest, .., highest] = self.0;
        if edge < lowest {
            return 1.0 - TAIL_CHANCE;
        }
        if edge >= highest {
            return TAIL_CHANCE;
        }
        let points = self.0.iter().zip(LEVELS);
        points
            .clone()
            .zip(points.skip(1))
            .find(|((a, _), (b, _))| **a <= edge && edge < **b)
            .map_or(TAIL_CHANCE, |((a, pa), (b, pb))| 1.0 - (pa + (pb - pa) * (edge - a) / (b - a)))
    }
}

/// Share of ensemble members with at least `amount`. `None` with too few members.
pub fn members_chance(values: &[f64], amount: RainAmount) -> Option<f64> {
    let finite = values.iter().filter(|v| v.is_finite()).count();
    if finite < MIN_MEMBERS || finite != values.len() {
        return None;
    }
    let wet = values.iter().filter(|v| **v >= amount.edge_mm()).count();
    Some(wet as f64 / finite as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn q(v: [f64; 5]) -> Quantiles {
        Quantiles::new(v.map(Some)).unwrap()
    }

    fn amount(tenths: u16) -> RainAmount {
        RainAmount::tenths_of_mm(tenths).unwrap()
    }

    #[test]
    fn known_values() {
        // The edge 0.05 is halfway between p25 = 0.0 and p50 = 0.1.
        assert!((q([0.0, 0.0, 0.1, 0.1, 0.3]).chance_at_least(amount(1)) - 0.625).abs() < 1e-12);
        assert_eq!(q([0.0; 5]).chance_at_least(amount(1)), TAIL_CHANCE);
        assert_eq!(q([1.0, 2.0, 3.0, 4.0, 5.0]).chance_at_least(amount(1)), 1.0 - TAIL_CHANCE);
        // Exactly on a percentile.
        assert!((q([0.0, 0.05, 0.2, 0.3, 0.4]).chance_at_least(amount(1)) - 0.75).abs() < 1e-12);
    }

    #[test]
    fn unusable_percentiles_give_nothing() {
        assert_eq!(Quantiles::new([Some(0.0), None, Some(0.0), Some(0.0), Some(0.0)]), None);
        assert_eq!(Quantiles::new([Some(0.0), Some(0.2), Some(0.1), Some(0.3), Some(0.4)]), None);
        assert_eq!(Quantiles::new([Some(0.0), Some(0.0), Some(0.0), Some(0.0), Some(f64::NAN)]), None);
        assert_eq!(Quantiles::new([Some(0.0), Some(0.0), Some(0.0), Some(0.0), Some(f64::INFINITY)]), None);
        assert_eq!(Quantiles::total(&[]), None);
        assert!(RainAmount::tenths_of_mm(0).is_err());
    }

    #[test]
    fn members() {
        let v: Vec<f64> = (0..20).map(|i| f64::from(i) * 0.1).collect();
        assert_eq!(members_chance(&v, amount(10)), Some(0.5));
        assert_eq!(members_chance(&v[..9], amount(10)), None);
    }

    prop_compose! {
        fn quantiles()(base in 0.0f64..5.0, steps in prop::array::uniform4(prop_oneof![Just(0.0), 0.0f64..4.0]))
            -> Quantiles {
            let mut v = [base; 5];
            for i in 0..4 { v[i + 1] = v[i] + steps[i]; }
            // Rounded the way the API rounds.
            q(v.map(|x| (x * 10.0).round() / 10.0))
        }
    }

    proptest! {
        #[test]
        fn never_certain(q in quantiles(), t in 1u16..200) {
            let c = q.chance_at_least(amount(t));
            prop_assert!((TAIL_CHANCE..=1.0 - TAIL_CHANCE).contains(&c));
        }

        #[test]
        fn more_rain_is_never_likelier(q in quantiles(), t in 1u16..200, extra in 0u16..100) {
            prop_assert!(q.chance_at_least(amount(t + extra)) <= q.chance_at_least(amount(t)) + 1e-12);
        }

        /// The answer always lies between the two percentiles around the threshold.
        #[test]
        fn agrees_with_the_percentiles(q in quantiles(), t in 1u16..200) {
            let c = q.chance_at_least(amount(t));
            let edge = amount(t).edge_mm();
            for (value, level) in q.0.into_iter().zip(LEVELS) {
                if value <= edge { prop_assert!(c <= 1.0 - level + 1e-12); }
                if value > edge { prop_assert!(c >= 1.0 - level - 1e-12); }
            }
        }

        #[test]
        fn a_longer_window_is_never_drier(hours in prop::collection::vec(quantiles(), 1..7), extra in quantiles(), t in 1u16..100) {
            let short = Quantiles::total(&hours).unwrap().chance_at_least(amount(t));
            let mut more = hours.clone();
            more.push(extra);
            prop_assert!(Quantiles::total(&more).unwrap().chance_at_least(amount(t)) >= short - 1e-12);
        }

        #[test]
        fn any_input_is_safe(v in prop::array::uniform5(prop::option::of(any::<f64>())), t in 1u16..) {
            if let Some(q) = Quantiles::new(v) {
                prop_assert!((0.0..=1.0).contains(&q.chance_at_least(amount(t))));
            }
        }
    }
}
