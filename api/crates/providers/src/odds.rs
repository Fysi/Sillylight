//! The chance of rain, from ensemble members or from percentiles.

use sl_core::RainEvent;

/// Used when the amount lies outside the 10th to 90th percentile. On 51 and 40 member ensembles at eight UK
/// landmarks the true share there averaged 1 to 5 percent.
const TAIL: f64 = 0.03;

const LEVELS: [f64; 5] = [0.10, 0.25, 0.50, 0.75, 0.90];

/// Fewest members that give a chance worth quoting. Our judgement.
const MIN_MEMBERS: usize = 10;

/// Amounts arrive in steps of 0.1 mm, so many sit exactly on a round number. Comparing half a step lower means
/// "at least 0.5 mm reported" and avoids a tie.
fn edge(event: RainEvent) -> f64 {
    event.min_mm() - 0.05
}

/// Share of the members that reach `event`. The caller makes sure that they are totals over its hours. `None`
/// with too few members, or when one of them is missing.
pub(crate) fn share_of_members(rain: &[Option<f32>], event: RainEvent) -> Option<f64> {
    if rain.len() < MIN_MEMBERS || rain.iter().any(Option::is_none) {
        return None;
    }
    let wet = rain.iter().flatten().filter(|mm| f64::from(**mm) >= edge(event)).count();
    Some(wet as f64 / rain.len() as f64)
}

/// The 10th, 25th, 50th, 75th and 90th percentile of the rain over some hours.
#[derive(Clone, Copy)]
pub(crate) struct RainPercentiles {
    mm: [f64; 5],
    hours: u8,
}

impl RainPercentiles {
    /// From those of each hour, assuming that wet hours come together. On real ensembles that was 4 to 8 points
    /// out on average for half a millimetre in six hours, and read slightly low. Treating the hours as
    /// independent was 30 points out. `None` when an hour's are out of order.
    pub fn total(hours: &[[f64; 5]]) -> Option<Self> {
        let ordered = |mm: &[f64; 5]| mm.iter().zip(mm.iter().skip(1)).all(|(a, b)| a <= b);
        if hours.is_empty() || !hours.iter().all(ordered) {
            return None;
        }
        let mut mm = [0.0; 5];
        for hour in hours {
            for (sum, v) in mm.iter_mut().zip(hour) {
                *sum += v;
            }
        }
        Some(Self { mm, hours: u8::try_from(hours.len()).ok()? })
    }

    /// Straight lines between the percentiles. `None` for an event over any other number of hours.
    pub fn chance_of(&self, event: RainEvent) -> Option<f64> {
        if event.period_h != self.hours {
            return None;
        }
        let edge = edge(event);
        let [lowest, .., highest] = self.mm;
        if edge < lowest {
            return Some(1.0 - TAIL);
        }
        if edge >= highest {
            return Some(TAIL);
        }
        let points = self.mm.iter().zip(LEVELS);
        let ((a, below), (b, above)) =
            points.clone().zip(points.skip(1)).find(|((a, _), (b, _))| **a <= edge && edge < **b)?;
        Some(1.0 - (below + (above - below) * (edge - a) / (b - a)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn tenths_in_one_hour(tenths: u16) -> RainEvent {
        RainEvent { min_mm_e2: tenths * 10, period_h: 1 }
    }

    fn chance(mm: [f64; 5], tenths: u16) -> f64 {
        RainPercentiles::total(&[mm]).unwrap().chance_of(tenths_in_one_hour(tenths)).unwrap()
    }

    #[test]
    fn known_chances() {
        // By hand: the edge 0.05 is halfway between the 25th percentile, 0.0, and the median, 0.1.
        assert!((chance([0.0, 0.0, 0.1, 0.1, 0.3], 1) - 0.625).abs() < 1e-12);
        assert!((chance([0.0; 5], 1) - 0.03).abs() < 1e-12);
        assert!((chance([1.0, 2.0, 3.0, 4.0, 5.0], 1) - 0.97).abs() < 1e-12);
        // Exactly on a percentile.
        assert!((chance([0.0, 0.05, 0.2, 0.3, 0.4], 1) - 0.75).abs() < 1e-12);
    }

    /// 0.70 was once published where 0.80 was right, because a one-hour chance stood beside six-hour ones.
    #[test]
    fn hours_that_do_not_match_the_event_give_no_answer() {
        let hour = [0.0, 0.1, 0.2, 0.4, 0.9];
        let six = RainPercentiles::total(&[hour; 6]).unwrap();
        assert!(six.chance_of(RainEvent::SIX_HOURS).is_some());
        assert_eq!(six.chance_of(RainEvent::HOURLY), None);
        assert_eq!(RainPercentiles::total(&[hour]).unwrap().chance_of(RainEvent::SIX_HOURS), None);
        assert!(RainPercentiles::total(&[]).is_none());
        assert!(RainPercentiles::total(&[[0.0, 0.2, 0.1, 0.3, 0.4]]).is_none(), "out of order");
    }

    #[test]
    fn members_are_counted() {
        let rain: Vec<Option<f32>> = (0..20_u8).map(|i| Some(f32::from(i) / 10.0)).collect();
        assert_eq!(share_of_members(&rain, tenths_in_one_hour(10)), Some(0.5));
        assert_eq!(share_of_members(&rain[..9], tenths_in_one_hour(10)), None, "too few");
        let with_a_hole: Vec<_> = rain.iter().copied().chain([None]).collect();
        assert_eq!(share_of_members(&with_a_hole, tenths_in_one_hour(10)), None);
    }

    /// Six-hour chances from hourly percentiles, against the real six-hour totals of the 18 members they were taken
    /// from, over the five and a half recorded days.
    #[test]
    fn close_to_what_real_members_say() {
        let recorded: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/uk_rain.json")).unwrap();
        let hourly = recorded["hourly"].as_object().unwrap();
        let members: Vec<Vec<f64>> = hourly
            .iter()
            .filter(|(name, _)| *name != "time")
            .map(|(_, column)| column.as_array().unwrap().iter().map_while(|mm| mm.as_f64()).collect())
            .collect();
        assert_eq!(members.len(), 18);
        let percentiles = |hour: usize| {
            let mut mm: Vec<f64> = members.iter().map(|m| m[hour]).collect();
            mm.sort_by(f64::total_cmp);
            LEVELS.map(|level| {
                let place = level * 17.0;
                let (below, above) = (mm[place.floor() as usize], mm[place.ceil() as usize]);
                below + (above - below) * place.fract()
            })
        };
        let mut off = Vec::new();
        for from in (0..members[0].len() - 5).step_by(6) {
            let totals: Vec<Option<f32>> =
                members.iter().map(|m| Some(m[from..from + 6].iter().sum::<f64>() as f32)).collect();
            let truth = share_of_members(&totals, RainEvent::SIX_HOURS).unwrap();
            let hours: Vec<[f64; 5]> = (from..from + 6).map(percentiles).collect();
            let ours = RainPercentiles::total(&hours).unwrap().chance_of(RainEvent::SIX_HOURS).unwrap();
            off.push((ours - truth).abs());
        }
        assert!(off.len() >= 20);
        let average = off.iter().sum::<f64>() / off.len() as f64;
        assert!(average < 0.08, "{average}");
    }

    prop_compose! {
        fn percentiles()(base in 0.0f64..5.0, steps in prop::array::uniform4(prop_oneof![Just(0.0), 0.0f64..4.0]))
            -> [f64; 5] {
            let mut mm = [base; 5];
            for i in 0..4 { mm[i + 1] = mm[i] + steps[i]; }
            // Rounded the way the API rounds.
            mm.map(|x| (x * 10.0).round() / 10.0)
        }
    }

    proptest! {
        #[test]
        fn more_rain_is_never_likelier(mm in percentiles(), t in 1u16..200, extra in 0u16..100) {
            let likely = chance(mm, t);
            prop_assert!((0.03..=0.97).contains(&likely));
            prop_assert!(chance(mm, t + extra) <= likely + 1e-12);
        }

        /// The answer always lies between the two percentiles around the amount.
        #[test]
        fn agrees_with_the_percentiles(mm in percentiles(), t in 1u16..200) {
            let edge = f64::from(t) / 10.0 - 0.05;
            for (value, level) in mm.into_iter().zip(LEVELS) {
                if value <= edge { prop_assert!(chance(mm, t) <= 1.0 - level + 1e-12); }
                if value > edge { prop_assert!(chance(mm, t) >= 1.0 - level - 1e-12); }
            }
        }
    }
}
