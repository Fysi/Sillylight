//! The one place where WeatherNext 3 meets other models. Google's terms and our own rules, as code:
//!
//! - It is one equal voice among the systems, so with n others it weighs 1/(n + 1).
//! - It needs at least two others, so it never stands alone and never weighs more than a third.
//! - Met Office data never comes in, because its licence (CC BY-SA) and Google's terms cannot both be met by one
//!   number. It is dropped before the systems are counted.
//! - What comes out can only be read rounded. The other models are public and so is this file, so the small share
//!   and the rounding are what keep Google's number from being worked out.
//! - A square gets one blend for each run of it, see [`crate::outlook::pair`]. A second average beside the same number
//!   would leave less room for it than the first.

use crate::model::Model;
use sl_core::{Chance, LicenceClass, Probability, RainEvent};

/// Fewest other systems beside which WeatherNext 3 may speak.
const MIN_OTHERS: usize = 2;

/// What is being blended, over the six hours of an outlook part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Quantity {
    /// 10th percentile of the temperature at the coldest hour, °C.
    Low,
    /// 90th percentile of the temperature at the warmest hour, °C.
    High,
    /// Mean, m/s.
    Wind,
    /// Mean, 0 to 100.
    Cloud,
    /// Chance of this event, 0 to 1. Carries the amount and the hours, so that unlike chances cannot meet.
    Rain(RainEvent),
}

/// What one model says about one quantity. It may be a raw WeatherNext 3 value, so it has no `Debug` and is never
/// stored.
pub(crate) struct Voice {
    pub model: Model,
    pub quantity: Quantity,
    pub value: f64,
}

/// The average, and who is in it. The number itself stays in here: it can only be taken out rounded.
pub(crate) struct Blended {
    value: f64,
    models: Vec<Model>,
}

/// Averages what the systems say about `quantity`. `None` when no open system says anything.
pub(crate) fn blend(quantity: Quantity, voices: &[Voice]) -> Option<Blended> {
    let mut included: Vec<&Voice> = voices
        .iter()
        .filter(|v| v.quantity == quantity && v.value.is_finite() && v.model.licence() == LicenceClass::Open)
        .collect();
    if included.is_empty() {
        return None;
    }
    if included.len() >= MIN_OTHERS {
        let weathernext = |v: &&Voice| {
            v.quantity == quantity && v.value.is_finite() && v.model.licence() == LicenceClass::WeatherNext
        };
        included.extend(voices.iter().find(weathernext));
    }
    let value = included.iter().map(|v| v.value).sum::<f64>() / included.len() as f64;
    Some(Blended { value, models: included.iter().map(|v| v.model).collect() })
}

impl Blended {
    pub fn models(&self) -> &[Model] {
        &self.models
    }

    pub fn systems(&self) -> u8 {
        u8::try_from(self.models.len()).unwrap_or(u8::MAX)
    }

    /// To a whole number, as for degrees.
    pub fn whole(&self) -> i16 {
        self.value.round() as i16
    }

    /// To a whole number, for what cannot be below zero.
    pub fn whole_up_from_zero(&self) -> u16 {
        self.value.round() as u16
    }

    /// To the nearest ten, at most 100.
    pub fn tens(&self) -> u8 {
        ((self.value / 10.0).round() * 10.0).min(100.0) as u8
    }

    /// In steps of 5%, never certain.
    pub fn chance(&self) -> Option<Chance> {
        Probability::clamped(self.value).map(Chance::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const OTHERS: [Model; 3] = [Model::IfsMean, Model::AifsMean, Model::GefsMean];
    const RAIN: Quantity = Quantity::Rain(RainEvent::SIX_HOURS);

    fn voice(model: Model, quantity: Quantity, value: f64) -> Voice {
        Voice { model, quantity, value }
    }

    fn voices(quantity: Quantity, others: &[f64], weathernext: Option<f64>) -> Vec<Voice> {
        let others = OTHERS.iter().zip(others).map(|(model, value)| voice(*model, quantity, *value));
        others.chain(weathernext.map(|value| voice(Model::WeatherNext, quantity, value))).collect()
    }

    fn value(quantity: Quantity, others: &[f64], weathernext: Option<f64>) -> Option<f64> {
        blend(quantity, &voices(quantity, others, weathernext)).map(|b| b.value)
    }

    #[test]
    fn weathernext_never_speaks_alone_or_beside_only_one_other() {
        assert_eq!(value(Quantity::High, &[], Some(9.0)), None);
        assert_eq!(value(Quantity::High, &[3.0], Some(9.0)), Some(3.0));
        // An equal voice: a third beside two others, a quarter beside three.
        assert_eq!(value(Quantity::High, &[3.0, 6.0], Some(12.0)), Some(7.0));
        assert_eq!(value(Quantity::High, &[3.0, 6.0, 9.0], Some(12.0)), Some(7.5));
        let blended = blend(Quantity::High, &voices(Quantity::High, &[3.0, 6.0], Some(12.0))).unwrap();
        assert_eq!(blended.models(), [Model::IfsMean, Model::AifsMean, Model::WeatherNext]);
        assert_eq!((blended.systems(), blended.whole()), (3, 7));
    }

    /// The proof mixed them, which their licences forbid.
    #[test]
    fn met_office_values_never_reach_a_blend_or_a_count() {
        for met_office in [Model::UkMean, Model::UkGlobalMembers] {
            let mut said = voices(Quantity::Wind, &[4.0], Some(20.0));
            said.push(voice(met_office, Quantity::Wind, 100.0));
            let blended = blend(Quantity::Wind, &said).unwrap();
            assert_eq!(blended.value, 4.0, "nor does it let WeatherNext 3 in as the second system");
            assert_eq!(blended.models(), [Model::IfsMean]);
            assert!(blend(Quantity::Wind, &[voice(met_office, Quantity::Wind, 100.0)]).is_none());
        }
    }

    #[test]
    fn unlike_chances_are_not_averaged() {
        let mut said = voices(RAIN, &[0.8, 0.8], None);
        said.push(voice(Model::WeatherNext, Quantity::Rain(RainEvent::HOURLY), 0.5));
        let blended = blend(RAIN, &said).unwrap();
        assert_eq!((blended.value, blended.systems()), (0.8, 2));
    }

    #[test]
    fn rounding() {
        let of = |value| Blended { value, models: Vec::new() };
        assert_eq!([-0.4, 0.5, -2.5, 11.49].map(|v| of(v).whole()), [0, 1, -3, 11]);
        assert_eq!([0.2, 3.5].map(|v| of(v).whole_up_from_zero()), [0, 4]);
        assert_eq!([0.0, 4.9, 5.0, 96.0, 100.0].map(|v| of(v).tens()), [0, 0, 10, 100, 100]);
        assert_eq!([0.0, 0.12, 0.13, 1.0].map(|v| of(v).chance().unwrap().percent()), [5, 10, 15, 95]);
    }

    /// A quantity with its public step, WeatherNext 3's value, and two or three from the others.
    fn said() -> impl Strategy<Value = (Quantity, f64, f64, Vec<f64>)> {
        let of =
            |q, step, lo: f64, hi: f64| (Just(q), Just(step), lo..hi, prop::collection::vec(lo..hi, 2..4));
        prop_oneof![
            of(Quantity::Low, 1.0, -20.0, 40.0),
            of(Quantity::Wind, 1.0, 0.0, 40.0),
            of(Quantity::Cloud, 10.0, 0.0, 100.0),
            of(RAIN, 0.05, 0.0, 1.0),
        ]
    }

    fn published(quantity: Quantity, others: &[f64], weathernext: f64) -> f64 {
        let blended = blend(quantity, &voices(quantity, others, Some(weathernext))).unwrap();
        match quantity {
            Quantity::Low | Quantity::High => f64::from(blended.whole()),
            Quantity::Wind => f64::from(blended.whole_up_from_zero()),
            Quantity::Cloud => f64::from(blended.tens()),
            Quantity::Rain(_) => f64::from(blended.chance().unwrap().percent()),
        }
    }

    proptest! {
        /// Suppose a reader knows every other model, this file and the count. What we publish still fits a
        /// WeatherNext 3 value about one and a half public steps away from the true one.
        #[test]
        fn the_published_number_does_not_pin_down_weathernext((quantity, step, truth, others) in said()) {
            // Just under half a step in the average, as seen through a share of 1/(n + 1).
            let shift = step * 0.499 * (others.len() + 1) as f64;
            prop_assert!(shift > step * 1.49);
            let same = |other: f64| published(quantity, &others, other) == published(quantity, &others, truth);
            prop_assert!(same(truth + shift) || same(truth - shift));
        }

        #[test]
        fn others_carry_at_least_two_thirds((quantity, _, truth, others) in said(), shift in 0.1f64..10.0) {
            let moved: Vec<f64> = others.iter().map(|v| v + shift).collect();
            let by = value(quantity, &moved, Some(truth)).unwrap() - value(quantity, &others, Some(truth)).unwrap();
            prop_assert!(by >= shift * 2.0 / 3.0 - 1e-9);
        }
    }
}
