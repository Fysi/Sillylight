//! What in the next 24 hours could hurt somebody, judged from the forecast alone.
//!
//! A limit counts as met when the chance of reaching it is 1 in 10 or more: gusts, heat and rain are read at the
//! 90th percentile, cold and visibility at the 10th. Limits without a source are our own judgement, set low on
//! purpose. None of this replaces an official warning.

use crate::{
    Scene,
    near_frost::{Air, GROUND, chance_below_zero},
    near_hours::{Slot, ahead, is_afternoon, runs},
    sky_odds::chance_up_to,
};
use sl_core::{
    Between, Input, NearForecast, Probability, RainEvent, RainOdds, Spread, UnixTime, WindowOdds, time::HOUR,
};

/// How far ahead a hazard sets the mood.
const HAZARD_HOURS: usize = 24;
/// "1 in 10 or more", for limits given as an amount.
pub const CAUTIOUS: f64 = 0.10;
/// When nobody checked the official warnings, jokes need every limit but those for fog and heat to be less than half as
/// likely as a limit that is met. So the margin is as wide as the forecast is unsure.
const MARGIN: f64 = 0.5;
/// How far ahead they need it. Our judgement: a danger later than this that does not meet its limit leaves time to
/// look again, and the forecast is renewed every hour.
const MARGIN_HOURS: i64 = 12;
/// Dangers of one kind this many hours apart are one stretch. Our judgement.
const GAP_H: usize = 2;

/// In the order they lead the forecast. The first three are wet as well, so they settle the coat too. Our judgement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Danger {
    Snow,
    HeavyRain,
    Thunder,
    StrongWind,
    Ice,
    Fog,
    Heat,
    Cold,
}

impl Danger {
    /// Whether its sentence gives all of its hours and one chance for them. The others name one hour, day or night,
    /// and nothing after the next 24 hours counts for them.
    fn names_its_hours(self) -> bool {
        matches!(self, Self::Snow | Self::HeavyRain | Self::Thunder | Self::Fog)
    }
}

/// A limit that is met, and when.
#[derive(Debug, Clone, PartialEq)]
pub struct Met {
    pub danger: Danger,
    /// A stretch of hours that meet it.
    pub window: Between,
    /// The hour it is at its worst.
    pub peak: UnixTime,
    /// The value at its worst, in the unit of the limit.
    pub worst: f64,
    /// How likely the limit is to be reached in the peak hour, or on that day for a day's rain. `None` when the
    /// source does not say enough. The chance for the whole stretch is at least this.
    pub chance: Option<Probability>,
}

/// What the next 24 hours hold.
#[derive(Debug, Clone, PartialEq)]
pub struct Dangers {
    /// By kind, and the worst stretch of each kind first.
    pub met: Vec<Met>,
    /// Inputs without which a hazard cannot be ruled out, each once.
    pub unknown: Vec<Input>,
    /// Every number is known, and those of the next 12 hours are well short of their limits.
    pub calm: bool,
    /// Something is bad enough for the official warnings to come before our own words, or nobody can rule that out.
    pub severe: bool,
}

/// One hazard number and its limits.
struct Check {
    danger: Danger,
    /// At this or worse, somebody could get hurt.
    limit: f64,
    /// At this or worse, it is severe. `None`: never by itself.
    severe: Option<f64>,
    worse: Worse,
    /// Whether the number covers the hour or is for the start of it.
    covers: Covers,
    read: fn(&Slot<'_>) -> Result<f64, Input>,
}

#[derive(PartialEq)]
enum Worse {
    High,
    Low,
}

#[derive(PartialEq)]
enum Covers {
    TheHour,
    ItsStart,
}

/// The limits for severe are our own judgement: likely rather than possible, or about what closes roads and schools.
const CHECKS: [Check; 8] = [
    // Any measurable snow. There is no depth in the forecast, so 1 cm of settled snow cannot be told apart.
    Check {
        danger: Danger::Snow,
        limit: CAUTIOUS,
        severe: Some(0.50),
        worse: Worse::High,
        covers: Covers::TheHour,
        read: |slot| slot.hour.and_then(|h| h.snow).map(f64::from).ok_or(Input::Snow),
    },
    // Millimetres in the hour. The Met Office calls a shower heavy from 10 mm an hour (fact sheet 3, "Water in
    // the atmosphere").
    Check {
        danger: Danger::HeavyRain,
        limit: HOUR_RAIN_MM,
        severe: Some(SEVERE_HOUR_RAIN_MM),
        worse: Worse::High,
        covers: Covers::TheHour,
        read: |slot| hourly_mm(slot, CAUTIOUS),
    },
    // One member in the 18 of the Met Office's ensemble is 5.6%. Smaller chances exist, because each member is
    // spread over the points around it: on 25 December 2026 2% of sites had one, and none reached this limit.
    Check {
        danger: Danger::Thunder,
        limit: 0.05,
        severe: Some(0.30),
        worse: Worse::High,
        covers: Covers::TheHour,
        read: |slot| slot.hour.and_then(|h| h.lightning).map(f64::from).ok_or(Input::Lightning),
    },
    // Metres per second. 20 is 45 mph and 26.8 is 60.
    Check {
        danger: Danger::StrongWind,
        limit: 20.0,
        severe: Some(26.8),
        worse: Worse::High,
        covers: Covers::TheHour,
        read: |slot| slot.read(|h| h.gust_ms.map(|s| s.p90), Input::Gusts),
    },
    // Chance that the ground freezes. Nobody knows here whether it is wet, so it counts as wet. Most clear winter
    // nights do it, so it is never severe by itself.
    Check {
        danger: Danger::Ice,
        limit: ICE_CHANCE,
        severe: None,
        worse: Worse::High,
        covers: Covers::ItsStart,
        read: ice_chance,
    },
    // Metres.
    Check {
        danger: Danger::Fog,
        limit: 200.0,
        severe: Some(50.0),
        worse: Worse::Low,
        covers: Covers::ItsStart,
        read: |slot| slot.read(|h| h.visibility_m.map(|s| s.p10), Input::Visibility),
    },
    Check {
        danger: Danger::Heat,
        limit: 30.0,
        severe: Some(35.0),
        worse: Worse::High,
        covers: Covers::ItsStart,
        read: |slot| slot.read(|h| h.feels_c.map(|s| s.p90), Input::FeelsLike),
    },
    Check {
        danger: Danger::Cold,
        limit: -8.0,
        severe: Some(-15.0),
        worse: Worse::Low,
        covers: Covers::ItsStart,
        read: |slot| slot.read(|h| h.feels_c.map(|s| s.p10), Input::FeelsLike),
    },
];

const HOUR_RAIN_MM: f64 = 10.0;
const HOUR_RAIN: RainEvent = RainEvent { min_mm_e2: 1_000, period_h: 1 };
const SEVERE_HOUR_RAIN_MM: f64 = 20.0;
const ICE_CHANCE: f64 = 0.30;
/// Anything under this is fog (WMO International Cloud Atlas).
const FOG_M: f64 = 1000.0;
/// The Met Office calls three days of 25 to 28 °C a heatwave, depending on the county. Within that, our judgement.
const HOT_C: f64 = 26.0;
const DAY_RAIN_MM: f64 = 30.0;
const DAY_RAIN: RainEvent = RainEvent { min_mm_e2: 3_000, period_h: 24 };
const SEVERE_DAY_RAIN_MM: f64 = 50.0;

impl Check {
    fn meets(&self, value: f64) -> bool {
        match self.worse {
            Worse::High => value >= self.limit,
            // "Under 200 m", but "-8 or colder".
            Worse::Low if self.danger == Danger::Fog => value < self.limit,
            Worse::Low => value <= self.limit,
        }
    }

    /// Well short of the limit. `value` is what [`Check::read`] made of the slot.
    ///
    /// Any fog is too close. The five percentiles we keep say little about how thick it gets: on 25 December 2026,
    /// where they gave 200 m less than a 1 in 20 chance in fog, the full files had more at 13% of the sites and hours.
    /// For wind they err towards caution 9 times in 10.
    ///
    /// Heat harms people below its limit too, and a forecast that is sure of 29 °C leaves hardly any margin.
    fn is_calm(&self, near: &NearForecast, slot: &Slot<'_>, value: f64) -> bool {
        let met = match self.danger {
            Danger::Fog => return value >= FOG_M,
            Danger::Heat => return value < HOT_C,
            Danger::Snow | Danger::Thunder | Danger::Ice => self.limit,
            Danger::HeavyRain | Danger::StrongWind | Danger::Cold => CAUTIOUS,
        };
        self.chance(near, slot, value).is_some_and(|chance| f64::from(chance) < met * MARGIN)
    }

    fn is_severe(&self, value: f64) -> bool {
        self.severe.is_some_and(|severe| self.badness(value) >= self.badness(severe))
    }

    fn badness(&self, value: f64) -> f64 {
        if self.worse == Worse::High { value } else { -value }
    }

    /// The chance of reaching the limit in one hour. `value` is what [`Check::read`] made of it.
    fn chance(&self, near: &NearForecast, slot: &Slot<'_>, value: f64) -> Option<Probability> {
        let hour = slot.hour?;
        #[allow(clippy::cast_possible_truncation, reason = "a small round number")]
        let limit = self.limit as f32;
        let up_to = |spread: Option<Spread>, bounds| chance_up_to(near, &spread?, limit, bounds);
        match self.danger {
            Danger::Snow | Danger::Thunder | Danger::Ice => Probability::clamped(value),
            Danger::HeavyRain => hour.rain.as_ref()?.chance_of(HOUR_RAIN),
            Danger::StrongWind => up_to(hour.gust_ms, 0.0..=f32::MAX).map(Probability::complement),
            Danger::Fog => up_to(hour.visibility_m, 0.0..=f32::MAX),
            Danger::Heat => up_to(hour.feels_c, f32::MIN..=f32::MAX).map(Probability::complement),
            Danger::Cold => up_to(hour.feels_c, f32::MIN..=f32::MAX),
        }
    }
}

/// Holds every limit against the next 24 hours.
pub fn dangers(scene: Scene<'_>, near: &NearForecast) -> Dangers {
    let slots = ahead(scene, near);
    let end = scene.now.plus(HAZARD_HOURS as i64 * HOUR);
    let soon = slots.iter().take_while(|slot| slot.at < end).count();
    let needs_margin = |slot: &Slot<'_>| slot.at < scene.now.plus(MARGIN_HOURS * HOUR);
    let mut found = Dangers { met: Vec::new(), unknown: Vec::new(), calm: true, severe: false };
    for check in &CHECKS {
        let values: Vec<Result<f64, Input>> = slots.iter().map(check.read).collect();
        for (slot, value) in slots.iter().zip(&values).take(soon) {
            // What was true at the start of this hour is in the past, so it need not be known.
            let is_past = check.covers == Covers::ItsStart && slot.at < scene.now;
            match value {
                Ok(value) => {
                    found.calm &= !needs_margin(slot) || check.is_calm(near, slot, *value);
                    found.severe |= check.is_severe(*value);
                }
                Err(_) if is_past => {}
                Err(input) => {
                    found.lacks(*input);
                    found.severe |= check.severe.is_some();
                }
            }
        }
        found.met.extend(stretches_that_meet(check, scene, near, &slots, &values, soon));
    }
    found.add_day_rain(near, &slots);
    found.met.sort_by_key(|met| met.danger);
    found
}

/// Those that begin within the first `soon` slots, and to their end if [`Danger::names_its_hours`]. Worst first: a small
/// chance of snow tonight must not hide a big one in the morning.
fn stretches_that_meet(
    check: &Check,
    scene: Scene<'_>,
    near: &NearForecast,
    slots: &[Slot<'_>],
    values: &[Result<f64, Input>],
    soon: usize,
) -> Vec<Met> {
    let meets = |value: &Result<f64, Input>| value.as_ref().is_ok_and(|v| check.meets(*v));
    let reach = if check.danger.names_its_hours() { values.len() } else { soon };
    let values = values.get(..reach).unwrap_or(values);
    let stretch = |run: std::ops::Range<usize>| {
        let window = Between::new(slots.get(run.start)?.at, slots.get(run.end.checked_sub(1)?)?.end());
        let known = slots.iter().zip(values).take(run.end).skip(run.start);
        let (peak, worst) = known
            .filter_map(|(slot, value)| Some((slot, (*value).ok()?)))
            .reduce(|a, b| if check.badness(b.1) > check.badness(a.1) { b } else { a })?;
        Some(Met {
            danger: check.danger,
            window,
            peak: peak.at,
            worst,
            chance: check.chance(near, peak, worst),
        })
    };
    // The words for ice name an afternoon or a night, so neither may stand for the other.
    let in_afternoon = |slot: &Slot<'_>| check.danger == Danger::Ice && is_afternoon(scene.clock, slot.at);
    let hours: Vec<_> = slots.iter().zip(values).collect();
    let runs_in = |part| runs(&hours, GAP_H, |(slot, value)| in_afternoon(slot) == part && meets(value));
    let runs = [true, false].into_iter().flat_map(runs_in).filter(|run| run.start < soon);
    let mut met: Vec<Met> = runs.filter_map(stretch).collect();
    met.sort_by(|a, b| check.badness(b.worst).total_cmp(&check.badness(a.worst)));
    met
}

impl Dangers {
    fn lacks(&mut self, input: Input) {
        self.calm = false;
        if !self.unknown.contains(&input) {
            self.unknown.push(input);
        }
    }

    /// Rain over a whole day. From the published 24-hour windows when they say enough. Otherwise from the hours:
    /// adding up what each has a 1 in 10 chance of reaching gives more than the day has a 1 in 10 chance of
    /// reaching, so it errs towards caution.
    fn add_day_rain(&mut self, near: &NearForecast, slots: &[Slot<'_>]) {
        let Some(from) = slots.first().map(|slot| slot.at) else { return };
        let hours = Between::new(from, from.plus(HAZARD_HOURS as i64 * HOUR));
        let wettest = |odds: f64| match wettest_day(near, hours, odds) {
            Some((day, mm)) => (day.window, Ok(mm), day.odds.chance_of(DAY_RAIN)),
            None => (hours, slots.iter().take(HAZARD_HOURS).map(|slot| hourly_mm(slot, odds)).sum(), None),
        };
        let (window, amount, chance): (_, Result<f64, Input>, _) = wettest(CAUTIOUS);
        self.calm &= wettest(CAUTIOUS * MARGIN).1.is_ok_and(|mm| mm < DAY_RAIN_MM);
        match amount {
            Ok(mm) if mm >= DAY_RAIN_MM => {
                self.severe |= mm >= SEVERE_DAY_RAIN_MM;
                if !self.met.iter().any(|met| met.danger == Danger::HeavyRain) {
                    self.met.push(Met {
                        danger: Danger::HeavyRain,
                        window,
                        peak: window.from,
                        worst: mm,
                        chance,
                    });
                }
            }
            Ok(_) => {}
            Err(input) => {
                self.lacks(input);
                self.severe = true;
            }
        }
    }
}

/// The published 24-hour window with the most rain at these `odds`, among those at least half inside `hours`.
/// `None` when they cannot rule out a wetter day: one stops short of saying how much could fall, or none covers
/// nearly all of it.
fn wettest_day(near: &NearForecast, hours: Between, odds: f64) -> Option<(&WindowOdds, f64)> {
    let shared = |w: Between| w.to.min(hours.to).since(w.from.max(hours.from));
    let is_day = |w: &&WindowOdds| w.odds.period_h == 24 && w.window.seconds() == 24 * HOUR;
    let days: Vec<&WindowOdds> =
        near.windows.iter().filter(is_day).filter(|w| shared(w.window) >= 12 * HOUR).collect();
    let amounts = days.iter().map(|w| Some((*w, amount_mm(&w.odds, odds, DAY_RAIN_MM)?)));
    let amounts = amounts.collect::<Option<Vec<_>>>()?;
    let wettest = amounts.into_iter().max_by(|a, b| a.1.total_cmp(&b.1));
    let is_covered = days.iter().any(|w| shared(w.window) >= 23 * HOUR);
    wettest.filter(|(_, mm)| is_covered || *mm >= DAY_RAIN_MM)
}

fn hourly_mm(slot: &Slot<'_>, odds: f64) -> Result<f64, Input> {
    let rain = slot.hour.and_then(|h| h.rain.as_ref()).filter(|rain| rain.period_h == 1);
    rain.and_then(|rain| amount_mm(rain, odds, HOUR_RAIN_MM)).ok_or(Input::Rain)
}

/// The amount that has a chance of `odds` of being reached, on a straight line between published amounts. `None` when
/// even the largest of them is likelier than that and it is less than `enough`: nobody said how bad it could get.
fn amount_mm(rain: &RainOdds, odds: f64, enough: f64) -> Option<f64> {
    let curve = rain.curve();
    let Some(last) = curve.iter().rposition(|(_, p)| f64::from(*p) >= odds) else { return Some(0.0) };
    let (mm, p) = curve.get(last).map(|(mm, p)| (f64::from(*mm), f64::from(*p)))?;
    match curve.get(last + 1).map(|(mm, p)| (f64::from(*mm), f64::from(*p))) {
        Some((next_mm, next_p)) => Some(mm + (p - odds) / (p - next_p) * (next_mm - mm)),
        None => (mm >= enough).then_some(mm),
    }
}

/// Chance that the ground is at or below freezing. By day it is as cold as the air at most.
fn ice_chance(slot: &Slot<'_>) -> Result<f64, Input> {
    let temp = slot.read(|h| h.temp_c.map(|s| s.p50), Input::Temperature)?;
    if !slot.no_sun {
        return Ok(chance_below_zero(temp));
    }
    let on_ground = |air: Air| chance_below_zero(air.surface_c(GROUND, 1.0));
    let at_worst = on_ground(Air::coldest(temp));
    match Air::of(slot) {
        Ok(air) => Ok(on_ground(air)),
        // Too warm to freeze even on the coldest kind of night, so what is missing is not needed.
        Err(_) if at_worst < ICE_CHANCE * MARGIN => Ok(at_worst),
        Err(input) => Err(input),
    }
}
