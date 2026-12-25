//! When to peg out the washing: Penman's evaporation formula (1948) applied to a wet towel.

use crate::{
    Label, Scene,
    answers::{Answer, AnswerKind, Inputs},
    near_frost::saturation_hpa,
    near_hours::{Slot, ahead, local_day},
    near_rain::{Rain, shown},
    near_sun::altitude_deg,
};
use sl_core::{Between, Input, LatLon, Say, Sunshine, time::HOUR};
use std::{collections::BTreeSet, ops::Range};

/// Water in a towel after the spin, kg per m² of hung cloth. A shirt has 0.18 and jeans 0.44. Our estimate.
const TOWEL: f64 = 0.27;
/// Folds, pegs and seams dry last. Our estimate.
const FOLDS: f64 = 1.25;
/// Wind at the height of a line is 0.7 of the wind at 10 m, and a garden lets 0.6 of that through. Our estimate.
const WIND_AT_LINE: f64 = 0.7 * 0.6;
/// Share of the sunshine that hanging cloth takes up. Our estimate.
const SUN_TAKEN: f64 = 0.3;
/// More sunshine than reaches the ground anywhere, in W/m².
const MOST_SUN: f32 = 1400.0;

/// Hours. Up to the first it is a drying day, and up to the second it still gets there.
const GOOD_H: f64 = 3.0;
const SLOW_H: f64 = 6.0;
/// The most rain risk worth taking with clean sheets, in percent as shown. Our judgement.
const RAIN_RISK: u8 = 20;

/// Hours outside that are long enough to dry it, and dry enough.
struct Spell {
    hours: Range<usize>,
    dry_in_h: f64,
}

pub fn washing(scene: Scene<'_>, inputs: Inputs<'_>) -> Answer {
    let slots = ahead(scene, inputs.near);
    let line = Line { slots: &slots, rain: Rain::new(inputs.near, &slots), sunshine: inputs.sunshine };
    let today = local_day(scene.clock, scene.now);
    let days = [today, local_day(scene.clock, today.to)].map(|day| line.daylight(scene, day));
    let first = |day: &Range<usize>| line.spell(day, GOOD_H).or_else(|| line.spell(day, SLOW_H));
    let spell = days.iter().find_map(first);

    let judged: Vec<usize> = match &spell {
        Some(spell) => spell.hours.clone().collect(),
        None => days.into_iter().flatten().collect(),
    };
    let missing: BTreeSet<Input> = judged.iter().flat_map(|hour| line.lacks(*hour)).collect();
    // Nights too long to dry anything need no forecast to say so.
    let is_known = judged.is_empty() || judged.iter().any(|hour| line.needs(*hour).is_empty());
    let hang = spell.as_ref().map(|spell| line.rain.between(&spell.hours));
    let say = match spell.zip(hang) {
        Some((spell, hang)) => Some(verdict(hang, spell.dry_in_h)),
        None => is_known.then_some(Say::WashingIndoors),
    };
    let is_solid = inputs.near.calibrated && !missing.contains(&Input::Radiation);
    Answer {
        kind: AnswerKind::Washing,
        label: if is_solid { Label::GoodEstimate } else { Label::RuleOfThumb },
        window: hang,
        say,
        missing: missing.into_iter().collect(),
        used_patch: false,
    }
}

#[allow(clippy::cast_possible_truncation, reason = "a few hours")]
fn verdict(hang: Between, dry_in_h: f64) -> Say {
    let is_good = dry_in_h < GOOD_H;
    let dry_in_h = dry_in_h as f32;
    if is_good { Say::WashingOut { hang, dry_in_h } } else { Say::WashingSlow { hang, dry_in_h } }
}

/// The line in the garden, hour by hour.
struct Line<'a> {
    slots: &'a [Slot<'a>],
    rain: Rain,
    sunshine: Option<&'a Sunshine>,
}

impl Line<'_> {
    /// Whole hours of a day that are still to come, with people up and the sun too. Dew undoes the rest.
    fn daylight(&self, scene: Scene<'_>, day: Between) -> Range<usize> {
        let at: LatLon = scene.cell.centre();
        let is_light =
            |slot: &Slot<'_>| altitude_deg(slot.at, at) > 0.0 && altitude_deg(slot.end(), at) > 0.0;
        let fits =
            |slot: &Slot<'_>| day.contains(slot.at) && slot.at >= scene.now && slot.awake && is_light(slot);
        let first = self.slots.iter().position(fits);
        let last = self.slots.iter().rposition(fits);
        first.zip(last).map_or(0..0, |(first, last)| first..last + 1)
    }

    /// The earliest time to hang a towel so that it dries within `limit_h` hours, before the day ends or rain is
    /// likely.
    fn spell(&self, day: &Range<usize>, limit_h: f64) -> Option<Spell> {
        day.clone().find_map(|start| {
            let dry_in_h = self.hours_to_dry(start..day.end).filter(|h| *h <= limit_h)?;
            let hours = start..start + whole_hours(dry_in_h);
            let risk = shown(self.rain.at_most(&hours)?.chance);
            (risk <= RAIN_RISK).then_some(Spell { hours, dry_in_h })
        })
    }

    /// `None` when it would still be damp at the end, or an hour is unknown before that.
    fn hours_to_dry(&self, hours: Range<usize>) -> Option<f64> {
        let mut left = FOLDS * TOWEL;
        for (hung, hour) in (0u32..).zip(hours) {
            let dried = self.dried_in(hour)?;
            if dried >= left {
                return Some(f64::from(hung) + left / dried);
            }
            left -= dried;
        }
        None
    }

    /// Water that leaves the cloth in one hour, kg/m². Without a sunshine figure it counts as dull.
    fn dried_in(&self, hour: usize) -> Option<f64> {
        let slot = self.slots.get(hour)?;
        let temp_c = temperature(slot).ok()?;
        let rate =
            drying_rate(temp_c, humidity(slot).ok()?, wind(slot).ok()?, self.sun_at(slot).unwrap_or(0.0));
        rate.is_finite().then_some(rate)
    }

    fn sun_at(&self, slot: &Slot<'_>) -> Option<f64> {
        let hour = self.sunshine?.hours.iter().find(|hour| hour.at == slot.at)?;
        Some(hour.shortwave_wm2).filter(|sun| (0.0..=MOST_SUN).contains(sun)).map(f64::from)
    }

    /// Inputs that this hour cannot do without and does not have.
    fn needs(&self, hour: usize) -> Vec<Input> {
        let Some(slot) = self.slots.get(hour) else { return Vec::new() };
        let rain = self.rain.at_most(&(hour..hour + 1)).map(|_| 0.0).ok_or(Input::Rain);
        [temperature(slot), humidity(slot), wind(slot), rain].into_iter().filter_map(Result::err).collect()
    }

    /// The same and the ones that would have helped.
    fn lacks(&self, hour: usize) -> Vec<Input> {
        let is_dull = self.slots.get(hour).is_some_and(|slot| self.sun_at(slot).is_none());
        self.needs(hour).into_iter().chain(is_dull.then_some(Input::Radiation)).collect()
    }
}

fn temperature(slot: &Slot<'_>) -> Result<f64, Input> {
    slot.read(|h| h.temp_c.map(|s| s.p50), Input::Temperature)
}

fn humidity(slot: &Slot<'_>) -> Result<f64, Input> {
    slot.read(|h| h.humidity.map(|s| s.p50), Input::Humidity)
}

fn wind(slot: &Slot<'_>) -> Result<f64, Input> {
    slot.read(|h| h.wind_ms.map(|s| s.p50), Input::Wind)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a few hours")]
fn whole_hours(h: f64) -> usize {
    (h.ceil() as usize).max(1)
}

/// Water that leaves hung cloth in an hour, kg/m². Both sides lose it to the air, and the sun warms it.
fn drying_rate(temp_c: f64, humidity: f64, wind_ms: f64, shortwave_wm2: f64) -> f64 {
    /// Pascals per degree at sea level.
    const PSYCHROMETRIC: f64 = 66.0;
    /// Joules to evaporate a kilogram at about 20 °C.
    const LATENT_HEAT: f64 = 2.45e6;
    let wind = (WIND_AT_LINE * wind_ms).max(0.3);
    // Heat carried by the air for each side, W/m²/K: Watmuff, Charters and Proctor (1977), for flat plates.
    let both_sides = 2.0 * (2.8 + 3.0 * wind);
    let saturated = saturation_hpa(temp_c) * 100.0;
    let deficit = saturated * (1.0 - humidity.clamp(0.0, 1.0));
    let slope = saturated * 17.62 * 243.12 / (243.12 + temp_c).powi(2);
    let watts = (slope * SUN_TAKEN * shortwave_wm2 + both_sides * deficit) / (slope + PSYCHROMETRIC);
    watts.max(0.0) * HOUR as f64 / LATENT_HEAT
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Expected values from a separate Python version of the formula.
    #[test]
    fn drying_rates() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 0.0005, "{a} is not {b}");
        near(drying_rate(20.0, 0.60, 4.0, 500.0), 0.2535);
        near(drying_rate(8.0, 0.85, 4.0, 50.0), 0.0382);
        near(drying_rate(12.0, 0.65, 7.0, 350.0), 0.1957);
        near(drying_rate(20.0, 1.0, 4.0, 0.0), 0.0);
    }
}
