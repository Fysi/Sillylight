use std::collections::BTreeMap;

use serde::Serialize;

use crate::model::{Model, System};
use crate::switch::Wn3Mode;
use crate::wn3::Wn3Value;

/// WeatherNext 3 takes part only beside at least this many other systems.
pub const MIN_OTHER_SYSTEMS: usize = 2;
/// WeatherNext 3 never weighs more than this.
pub const MAX_WN3_SHARE: f64 = 0.5;
/// Below this lead time the Met Office models serve the forecast and WeatherNext 3 is only scored.
const SERVE_FROM_LEAD_SECS: i64 = 48 * 3_600;

/// What is being blended. Each has a fixed public rounding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub enum Quantity {
    Temperature,
    /// 10th percentile of temperature.
    TemperatureLow,
    /// 90th percentile of temperature.
    TemperatureHigh,
    DewPoint,
    WindSpeed,
    WindDirection,
    CloudCover,
    PressureMsl,
    ShortwaveRadiation,
    /// 0 to 1.
    RainChance,
}

impl Quantity {
    pub const ALL: [Self; 10] = [
        Self::Temperature,
        Self::TemperatureLow,
        Self::TemperatureHigh,
        Self::DewPoint,
        Self::WindSpeed,
        Self::WindDirection,
        Self::CloudCover,
        Self::PressureMsl,
        Self::ShortwaveRadiation,
        Self::RainChance,
    ];

    /// Public values are multiples of this. It is what stops a reader who knows the other models
    /// from working out Google's number, so do not make it finer without redoing the sums in
    /// `published_values_do_not_pin_down_wn3`.
    pub fn public_step(self) -> f64 {
        match self {
            Self::Temperature | Self::TemperatureLow | Self::TemperatureHigh | Self::DewPoint => 1.0,
            Self::WindSpeed | Self::PressureMsl => 1.0,
            Self::WindDirection | Self::CloudCover => 10.0,
            Self::ShortwaveRadiation => 25.0,
            Self::RainChance => 0.05,
        }
    }
}

/// A value from any model except WeatherNext 3.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OtherValue {
    system: System,
    value: f64,
}

impl OtherValue {
    /// `None` for WeatherNext 3 and for values that are not finite.
    pub fn new(model: Model, value: f64) -> Option<Self> {
        (model != Model::WeatherNext3 && value.is_finite()).then_some(Self { system: model.system(), value })
    }
}

/// The time a value describes, and the present.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct When {
    pub valid_time: i64,
    pub now: i64,
}

/// A blended value for internal use. It cannot be serialised: call [`Blended::publish`].
#[derive(Clone, Copy, PartialEq)]
pub struct Blended {
    quantity: Quantity,
    value: f64,
    wn3_share: f64,
}

impl core::fmt::Debug for Blended {
    /// Without the share or the unrounded value, so neither reaches a log.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Blended({:?})", self.publish())
    }
}

/// The only blended form that may leave the API.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PublicValue {
    pub value: f64,
    /// Show the "blends several models" label for this hour.
    pub includes_weathernext3: bool,
}

impl Blended {
    /// Full precision, for calculations inside the engine. Never return it from an endpoint.
    pub fn unrounded_for_engine(&self) -> f64 {
        self.value
    }

    pub fn publish(&self) -> PublicValue {
        let step = self.quantity.public_step();
        let steps = (self.value / step).round();
        let value = match self.quantity {
            // Counted in twentieths so that 0.15 prints as 0.15. Never 0 or 1.
            Quantity::RainChance => steps.clamp(1.0, 19.0) / 20.0,
            Quantity::WindDirection => (steps * step).rem_euclid(360.0),
            _ => steps * step,
        };
        // Adding zero turns -0.0 into 0.0.
        PublicValue { value: value + 0.0, includes_weathernext3: self.wn3_share > 0.0 }
    }
}

/// The one place where WeatherNext 3 meets a public forecast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlendPolicy {
    mode: Wn3Mode,
    max_share: f64,
}

impl BlendPolicy {
    /// `max_share` is held between 0 and [`MAX_WN3_SHARE`]; anything that is not a number means 0.
    pub fn new(mode: Wn3Mode, max_share: f64) -> Self {
        let max_share = if max_share.is_nan() { 0.0 } else { max_share.clamp(0.0, MAX_WN3_SHARE) };
        Self { mode, max_share }
    }

    /// Averages the systems, and adds WeatherNext 3 as one more equal voice when the rules allow.
    ///
    /// Rules: the switch is on, the time is at least 48 hours ahead, the value is for this quantity
    /// and time, and at least two other systems are present. Otherwise the result is exactly the
    /// average of the others, and `None` when there are none.
    pub fn blend(
        &self,
        quantity: Quantity,
        when: When,
        others: &[OtherValue],
        wn3: Option<&Wn3Value>,
    ) -> Option<Blended> {
        let mut systems: BTreeMap<System, Mean> = BTreeMap::new();
        for other in others {
            systems.entry(other.system).or_default().add(encode(quantity, other.value));
        }
        let mut base = Mean::default();
        for mean in systems.values() {
            base.add(mean.get()?);
        }
        let base_point = base.get()?;

        let count = systems.len();
        let wn3 = wn3.filter(|w| {
            count >= MIN_OTHER_SYSTEMS
                && self.mode.may_blend()
                && when.valid_time.saturating_sub(when.now) >= SERVE_FROM_LEAD_SECS
                && w.is_for(quantity, when.valid_time)
        });
        let share = if wn3.is_some() { self.max_share.min(1.0 / (count as f64 + 1.0)) } else { 0.0 };
        let point = match wn3 {
            Some(w) if share > 0.0 => {
                let w = encode(quantity, w.raw());
                (base_point.0 * (1.0 - share) + w.0 * share, base_point.1 * (1.0 - share) + w.1 * share)
            }
            _ => base_point,
        };
        Some(Blended { quantity, value: decode(quantity, point)?, wn3_share: share })
    }
}

#[derive(Default, Clone, Copy)]
struct Mean {
    sum: (f64, f64),
    count: u32,
}

impl Mean {
    fn add(&mut self, p: (f64, f64)) {
        self.sum.0 += p.0;
        self.sum.1 += p.1;
        self.count += 1;
    }

    fn get(&self) -> Option<(f64, f64)> {
        let n = f64::from(self.count);
        (self.count > 0).then(|| (self.sum.0 / n, self.sum.1 / n))
    }
}

/// Directions are averaged as arrows, so 350 and 10 degrees give 0 and not 180.
fn encode(quantity: Quantity, value: f64) -> (f64, f64) {
    if quantity == Quantity::WindDirection {
        let r = value.to_radians();
        (r.cos(), r.sin())
    } else {
        (value, 0.0)
    }
}

fn decode(quantity: Quantity, point: (f64, f64)) -> Option<f64> {
    let value = if quantity == Quantity::WindDirection {
        // Opposing arrows cancel out: there is no honest direction to give.
        if point.0.hypot(point.1) < 0.05 {
            return None;
        }
        point.1.atan2(point.0).to_degrees().rem_euclid(360.0)
    } else {
        point.0
    };
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const NOW: i64 = 1_798_192_000;
    const LATER: When = When { valid_time: NOW + 72 * 3_600, now: NOW };
    const OTHER_MODELS: [Model; 5] = [
        Model::EcmwfIfsMean,
        Model::EcmwfAifsMean,
        Model::UkmoGlobalMean,
        Model::NcepGefsMean,
        Model::CmcGepsMembers,
    ];

    fn others(values: &[f64]) -> Vec<OtherValue> {
        OTHER_MODELS.iter().zip(values).map(|(m, v)| OtherValue::new(*m, *v).unwrap()).collect()
    }

    fn google(q: Quantity, v: f64) -> Wn3Value {
        Wn3Value::for_test(q, LATER.valid_time, v)
    }

    fn on(share: f64) -> BlendPolicy {
        BlendPolicy::new(Wn3Mode::On, share)
    }

    #[test]
    fn never_alone_and_never_with_only_one() {
        let w = google(Quantity::Temperature, 9.0);
        assert_eq!(on(0.5).blend(Quantity::Temperature, LATER, &[], Some(&w)), None);
        let one = on(0.5).blend(Quantity::Temperature, LATER, &others(&[3.25]), Some(&w)).unwrap();
        assert_eq!(one.unrounded_for_engine(), 3.25);
        assert!(!one.publish().includes_weathernext3);
        // The same system twice is still one system.
        let twice = [
            OtherValue::new(Model::EcmwfIfsMean, 3.0).unwrap(),
            OtherValue::new(Model::EcmwfIfsMembers, 4.0).unwrap(),
        ];
        let b = on(0.5).blend(Quantity::Temperature, LATER, &twice, Some(&w)).unwrap();
        assert_eq!((b.unrounded_for_engine(), b.publish().includes_weathernext3), (3.5, false));
    }

    /// Written out as numbers on purpose: changing a rule must fail a test, not move it.
    #[test]
    fn the_rules_themselves() {
        assert_eq!((MIN_OTHER_SYSTEMS, MAX_WN3_SHARE, SERVE_FROM_LEAD_SECS), (2, 0.5, 172_800));
        let steps = [1.0, 1.0, 1.0, 1.0, 1.0, 10.0, 10.0, 1.0, 25.0, 0.05];
        for (quantity, step) in Quantity::ALL.into_iter().zip(steps) {
            assert_eq!(quantity.public_step(), step, "{quantity:?}");
        }
        for (asked, held) in [(0.9, 0.5), (-1.0, 0.0), (f64::NAN, 0.0), (f64::INFINITY, 0.5), (0.2, 0.2)] {
            assert_eq!(BlendPolicy::new(Wn3Mode::On, asked).max_share, held);
        }
    }

    #[test]
    fn wn3_cannot_pose_as_another_model() {
        assert_eq!(OtherValue::new(Model::WeatherNext3, 1.0), None);
        assert_eq!(OtherValue::new(Model::EcmwfIfsMean, f64::NAN), None);
    }

    #[test]
    fn two_others_give_wn3_an_equal_third() {
        let b = on(0.5)
            .blend(
                Quantity::Temperature,
                LATER,
                &others(&[3.0, 6.0]),
                Some(&google(Quantity::Temperature, 12.0)),
            )
            .unwrap();
        assert!((b.unrounded_for_engine() - 7.0).abs() < 1e-9);
        assert_eq!(b.publish(), PublicValue { value: 7.0, includes_weathernext3: true });
    }

    #[test]
    fn stays_private_under_48_hours_and_for_other_hours() {
        let q = Quantity::Temperature;
        let o = others(&[3.0, 6.0]);
        for (lead, expected) in [(48 * 3_600 - 1, false), (48 * 3_600, true)] {
            let when = When { valid_time: NOW + lead, now: NOW };
            let w = Wn3Value::for_test(q, when.valid_time, 12.0);
            assert_eq!(
                on(0.5).blend(q, when, &o, Some(&w)).unwrap().publish().includes_weathernext3,
                expected
            );
        }
        let wrong_hour = Wn3Value::for_test(q, LATER.valid_time + 3_600, 12.0);
        let wrong_quantity = google(Quantity::DewPoint, 12.0);
        for w in [wrong_hour, wrong_quantity] {
            assert!(!on(0.5).blend(q, LATER, &o, Some(&w)).unwrap().publish().includes_weathernext3);
        }
    }

    #[test]
    fn directions_blend_around_north() {
        let b = on(0.0).blend(Quantity::WindDirection, LATER, &others(&[350.0, 10.0]), None).unwrap();
        assert_eq!(b.publish().value, 0.0);
        assert_eq!(on(0.0).blend(Quantity::WindDirection, LATER, &others(&[90.0, 270.0]), None), None);
    }

    #[test]
    fn public_json_holds_a_value_and_a_flag_only() {
        let b = on(0.5)
            .blend(
                Quantity::RainChance,
                LATER,
                &others(&[0.1, 0.2]),
                Some(&google(Quantity::RainChance, 0.15)),
            )
            .unwrap();
        assert_eq!(
            serde_json::to_string(&b.publish()).unwrap(),
            r#"{"value":0.15,"includes_weathernext3":true}"#
        );
        assert_eq!(format!("{b:?}"), "Blended(PublicValue { value: 0.15, includes_weathernext3: true })");
    }

    /// A quantity, WeatherNext 3's value, and at least `fewest` values from other systems.
    fn scalar(fewest: usize) -> impl Strategy<Value = (Quantity, f64, Vec<f64>)> {
        let of = move |q, lo: f64, hi: f64| (Just(q), lo..hi, prop::collection::vec(lo..hi, fewest..6));
        prop_oneof![
            of(Quantity::Temperature, -20.0, 40.0),
            of(Quantity::DewPoint, -20.0, 25.0),
            of(Quantity::WindSpeed, 0.0, 40.0),
            of(Quantity::CloudCover, 0.0, 100.0),
            of(Quantity::PressureMsl, 940.0, 1050.0),
            of(Quantity::ShortwaveRadiation, 0.0, 1000.0),
            of(Quantity::RainChance, 0.0, 1.0),
        ]
    }

    proptest! {
        /// Fewer than two other systems: WeatherNext 3 changes nothing at all.
        #[test]
        fn below_two_others_wn3_has_no_effect((q, w, o) in scalar(0), share in 0.0f64..2.0) {
            let o = others(&o);
            let without = on(share).blend(q, LATER, &o, None);
            let with = on(share).blend(q, LATER, &o, Some(&google(q, w)));
            if o.len() < MIN_OTHER_SYSTEMS {
                prop_assert_eq!(with, without);
            } else {
                prop_assert!(with.is_some());
            }
        }

        /// The other models always carry at least half the weight.
        #[test]
        fn others_carry_at_least_half((q, w, o) in scalar(MIN_OTHER_SYSTEMS), share in any::<f64>(), shift in 0.1f64..10.0) {
            let at = |d: f64| {
                let moved: Vec<f64> = o.iter().take(5).map(|x| x + d).collect();
                on(share).blend(q, LATER, &others(&moved), Some(&google(q, w))).unwrap()
            };
            let moved = at(shift).unrounded_for_engine() - at(0.0).unrounded_for_engine();
            prop_assert!(moved >= shift * (1.0 - MAX_WN3_SHARE) - 1e-9);
            prop_assert!(at(0.0).wn3_share <= MAX_WN3_SHARE);
        }

        /// The strongest reader imaginable knows every other model, the rule and the share. Even so
        /// the public value fits WeatherNext 3 values at least one public step apart from the true
        /// one, so it cannot be recovered to better than the step we publish.
        #[test]
        fn published_values_do_not_pin_down_wn3((q, w, o) in scalar(MIN_OTHER_SYSTEMS), share in 0.01f64..=0.5) {
            let o = others(&o);
            let public = |w: f64| on(share).blend(q, LATER, &o, Some(&google(q, w))).unwrap();
            let truth = public(w);
            // Move by just under half a step in the output, seen through the share.
            let shift = q.public_step() * 0.499 / truth.wn3_share;
            prop_assert!(shift >= q.public_step() * 0.998);
            let same = |d: f64| public(w + d).publish() == truth.publish();
            prop_assert!(same(shift) || same(-shift));
        }

        /// The kill switch gives exactly the forecast that never had WeatherNext 3.
        #[test]
        fn switched_off_equals_never_there((q, w, o) in scalar(0), share in 0.0f64..1.0, off: bool) {
            let mode = if off { Wn3Mode::Off } else { Wn3Mode::ScoreOnly };
            let o = others(&o);
            let killed = BlendPolicy::new(mode, share).blend(q, LATER, &o, Some(&google(q, w)));
            prop_assert_eq!(killed, on(share).blend(q, LATER, &o, None));
            prop_assert!(killed.is_none_or(|b| !b.publish().includes_weathernext3));
        }

        #[test]
        fn a_blend_stays_inside_its_inputs((q, w, o) in scalar(0), share in 0.0f64..1.0) {
            let used: Vec<f64> = o.iter().take(5).copied().collect();
            if let Some(b) = on(share).blend(q, LATER, &others(&used), Some(&google(q, w))) {
                let lo = used.iter().copied().fold(w, f64::min);
                let hi = used.iter().copied().fold(w, f64::max);
                prop_assert!((lo - 1e-9..=hi + 1e-9).contains(&b.unrounded_for_engine()));
            }
        }

        #[test]
        fn chances_are_never_0_or_100(o in prop::collection::vec(0.0f64..=1.0, 1..6), w in 0.0f64..=1.0) {
            let q = Quantity::RainChance;
            let v = on(0.5).blend(q, LATER, &others(&o), Some(&google(q, w))).unwrap().publish().value;
            prop_assert!((0.05..=0.95).contains(&v));
            prop_assert!((v * 20.0 - (v * 20.0).round()).abs() < 1e-9);
        }

        #[test]
        fn directions_stay_on_the_compass(o in prop::collection::vec(-720.0f64..720.0, 1..6), w in 0.0f64..360.0) {
            let q = Quantity::WindDirection;
            if let Some(b) = on(0.5).blend(q, LATER, &others(&o), Some(&google(q, w))) {
                prop_assert!((0.0..360.0).contains(&b.publish().value));
            }
        }
    }
}
