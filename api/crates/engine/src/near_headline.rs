//! The one sentence: what a person who reads nothing else needs to know.

use crate::{
    Scene,
    near_dangers::{CAUTIOUS, Danger, Dangers, Met},
    near_days::whole_degrees,
    near_hours::{Slot, ahead, is_afternoon, local_day, runs},
    near_rain::{Odds, Rain, shown},
    voice::warning_in_force,
};
use sl_core::{
    Between, Chance, ChanceOf, Hour, Input, Mood, NearForecast, Probability, RainEvent, Say, UnixTime,
    Warnings, time::HOUR,
};
use std::{
    collections::HashSet,
    mem::{Discriminant, discriminant},
    ops::Range,
};

/// The sentence covers this many waking hours. A dry one may reach further, and so may one that would
/// stop just before the worst of the rain.
const LOOK_AWAKE_H: usize = 12;
const DRY_AWAKE_H: usize = 18;
/// A dry spell shorter than this is not worth leading with.
const MIN_DRY_H: usize = 3;
/// Chances above this get a mention, in percent as shown. Up to here people hear "you'll be fine", as in
/// [`Say::reassures`].
const POSSIBLE: u8 = 20;
const LIKELY: u8 = 50;
/// Rain that is only possible for longer than this, or that could start at any time in more hours than this, is
/// "showers": no one start is worth naming.
const LONG_H: usize = 6;
/// Unless this many hours in a row are each likelier than this to be wet, in percent as shown. Then it is steady rain,
/// whenever it starts. Our judgement.
const STEADY_H: usize = 3;
const STEADY: u8 = 75;
/// Fewer waking hours than this are not "all day".
const ALL_DAY_H: usize = 6;
/// What the chance of any measurable snow in an hour is held against.
const MEASURABLE: RainEvent = RainEvent { min_mm_e2: 10, period_h: 1 };
/// A danger less likely than this gives way to other dangers and to rain that is likely, and stands beside them.
const SLIM: f64 = 0.30;

/// A fact fit to lead, with the odds behind it and the moment it stops being true.
#[derive(Debug, Clone, PartialEq)]
pub struct Lead {
    pub say: Say,
    pub odds: Option<Backing>,
    pub until: Option<UnixTime>,
}

/// The odds behind a sentence, and what they are odds of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Backing {
    pub odds: Odds,
    pub of: ChanceOf,
    pub window: Between,
}

/// Everything fit to say about the hours ahead. The first leads, and the rest stand beside it.
pub fn leads(
    scene: Scene<'_>,
    near: &NearForecast,
    found: &Dangers,
    warnings: &Warnings,
    mood: Mood,
) -> (Lead, Vec<Lead>) {
    let slots = ahead(scene, near);
    let rain = RainLead::new(scene, near, &slots).choose(mood != Mood::Hazard);
    let is_likely =
        rain.as_ref().is_some_and(|lead| lead.odds.is_some_and(|odds| shown(odds.odds.chance) > LIKELY));
    let (slim, grave): (Vec<&Met>, Vec<&Met>) = found.met.iter().partition(|met| met.is_slim());
    let danger = |met: &Met| danger_lead(scene, near, met);

    let mut leads: Vec<Lead> = Vec::new();
    if warning_in_force(warnings) {
        leads.push(Lead { say: Say::WarningInForce, odds: None, until: warnings.active_until });
    }
    leads.extend(grave.into_iter().filter_map(danger));
    let slim = slim.into_iter().filter_map(danger);
    if is_likely {
        leads.extend(rain.into_iter().chain(slim));
    } else {
        leads.extend(slim.chain(rain));
    }
    let mut told = HashSet::new();
    leads.retain(|lead| lead.day(scene).is_none_or(|day| told.insert(day)));
    let mut leads = leads.into_iter();
    let first = leads.next().unwrap_or_else(|| nothing_to_say(&slots, found));
    (first, leads.collect())
}

impl Lead {
    /// The kind of danger and the day, afternoon or night that it names. Its worst hour stands for all the others
    /// then, so a second line would only repeat it. `None` for what names its hours.
    fn day(&self, scene: Scene<'_>) -> Option<(Discriminant<Say>, i64, bool)> {
        let (day, in_afternoon) = match self.say {
            Say::StrongWind { peak: t, .. } | Say::Heat { day: t, .. } | Say::Cold { day: t, .. } => {
                (t, false)
            }
            // A night runs from noon to noon, and is not what people call its afternoon.
            Say::Ice { night, .. } => (night.plus(NOON * HOUR), is_afternoon(scene.clock, night)),
            _ => return None,
        };
        Some((discriminant(&self.say), scene.clock.local_day(day), in_afternoon))
    }
}

/// Nothing is wrong that anyone can see, but it cannot be called dry either.
fn nothing_to_say(slots: &[Slot<'_>], found: &Dangers) -> Lead {
    let is_known = |hour: &Hour| hour.rain.is_some() || hour.temp_c.is_some();
    let has_forecast = slots.iter().any(|slot| slot.hour.is_some_and(is_known));
    // Rain matters most to whoever reads one line.
    let input = found.unknown.iter().find(|input| **input == Input::Rain).or(found.unknown.first());
    let missing = Say::Missing { input: input.copied().unwrap_or(Input::Rain) };
    Lead { say: if has_forecast { missing } else { Say::NoForecast }, odds: None, until: None }
}

impl Met {
    fn is_slim(&self) -> bool {
        self.chance.is_some_and(|chance| chance.get() < SLIM)
    }
}

#[allow(clippy::cast_possible_truncation, reason = "back to the f32 it came from")]
fn danger_lead(scene: Scene<'_>, near: &NearForecast, met: &Met) -> Option<Lead> {
    let Met { danger, window, peak, worst, chance } = *met;
    let shown = chance.map(Chance::from);
    let worst = worst as f32;
    let say = match danger {
        Danger::Snow => Say::Snow { window, chance: shown? },
        Danger::HeavyRain => Say::HeavyRain { window, chance: shown },
        Danger::Thunder => Say::Thunder { window, chance: shown? },
        Danger::StrongWind => Say::StrongWind { gust_ms: worst, peak },
        Danger::Ice => Say::Ice { night: night_of(scene, peak), chance: shown? },
        Danger::Fog => Say::Fog { window, chance: shown },
        Danger::Heat => Say::Heat { high_c: high_on(scene, near, peak)?, day: peak },
        Danger::Cold => Say::Cold { feels_c: whole_degrees(worst), day: peak },
    };
    // Once the peak is over, "strongest around 3pm" is history.
    let until = if danger == Danger::StrongWind { peak.plus(HOUR) } else { window.to };
    let of = match danger {
        Danger::Snow => Some(ChanceOf::Snow),
        Danger::HeavyRain => Some(ChanceOf::HeavyRain),
        Danger::Thunder => Some(ChanceOf::Thunder),
        Danger::Ice => Some(ChanceOf::Ice),
        Danger::Fog => Some(ChanceOf::Fog),
        // Their words name no chance, and one without words would be a riddle.
        Danger::StrongWind | Danger::Heat | Danger::Cold => None,
    };
    let odds = chance.zip(of).map(|(chance, of)| Backing { odds: Odds { chance, event: None }, of, window });
    Some(Lead { say, odds, until: Some(until) })
}

/// A moment in the night that `t` belongs to, for words like "tonight". The small hours belong to the evening
/// before, unless they are already here.
fn night_of(scene: Scene<'_>, t: UnixTime) -> UnixTime {
    let is_small_hours = scene.clock.local(t).hour < NOON;
    if is_small_hours { scene.clock.midnight(t).plus(-1).max(scene.now) } else { t }
}

const NOON: i64 = 12;

/// The warmest hour that is left of the local day that holds `t`. The limit was met by how it could feel, which is not what
/// "a high of" means.
fn high_on(scene: Scene<'_>, near: &NearForecast, t: UnixTime) -> Option<i16> {
    let day = local_day(scene.clock, t);
    let left = Between::new(day.from.max(scene.now.hour_floor()), day.to);
    let temps = near.within(left).filter_map(|hour| hour.temp_c);
    temps.map(|spread| spread.p50).filter(|c| c.is_finite()).reduce(f32::max).map(whole_degrees)
}

/// Rain or its absence. `None` when nobody published enough to say.
pub struct RainLead<'a> {
    scene: Scene<'a>,
    slots: &'a [Slot<'a>],
    rain: Rain,
    /// The hours the sentence is about.
    look: Range<usize>,
}

impl<'a> RainLead<'a> {
    pub fn new(scene: Scene<'a>, near: &NearForecast, slots: &'a [Slot<'a>]) -> Self {
        let look = 0..waking_hours(slots, LOOK_AWAKE_H);
        Self { scene, slots, rain: Rain::new(near, slots), look }
    }

    /// `may_comfort` is false during a hazard, when nothing that [`Say::reassures`] may be said.
    pub fn choose(mut self, may_comfort: bool) -> Option<Lead> {
        let lead = self.within_the_look(may_comfort)?;
        let Some(told) = lead.odds.filter(|_| !matches!(lead.say, Say::Dry { .. })) else {
            return Some(lead);
        };
        let is_awake = |hour: &usize| self.slots.get(*hour).is_some_and(|slot| slot.awake);
        let goes_on = (self.look.end..).take_while(|h| is_awake(h) && self.is_above(POSSIBLE, *h)).count();
        let rest = self.look.end..self.look.end + goes_on;
        // An hour that is likelier to be wet than all that was told: the sentence stopped just before the worst.
        let is_cut = told.window.to == self.rain.between(&self.look).to
            && rest.clone().any(|hour| self.is_above(shown(told.odds.chance), hour));
        if !is_cut {
            return Some(lead);
        }
        self.look.end = rest.end;
        self.within_the_look(may_comfort)
    }

    fn within_the_look(&self, may_comfort: bool) -> Option<Lead> {
        let awake = |hour: usize| hour == 0 || self.slots.get(hour).is_some_and(|slot| slot.awake);
        self.wet(may_comfort, awake)
            .or_else(|| self.dry().filter(|_| may_comfort))
            .or_else(|| self.wet(may_comfort, |_| true))
            .or_else(|| self.least().filter(|_| may_comfort))
    }

    /// The first thing that applies, counting only the hours that `counts` picks.
    fn wet(&self, may_comfort: bool, counts: impl Fn(usize) -> bool) -> Option<Lead> {
        let hours: Vec<usize> = self.look.clone().collect();
        let above = |limit: u8| {
            let is_in = |hour: &usize| counts(*hour) && self.is_above(limit, *hour);
            runs(&hours, 1, is_in)
        };
        let window = |limit: u8| self.window_above(limit, &counts);
        if let Some(run) = above(LIKELY).into_iter().next() {
            return self
                .all_day(&run)
                .or_else(|| self.easing(&run).filter(|_| may_comfort))
                .or_else(|| self.starting(&run));
        }
        if let Some(showers) = window(LIKELY) {
            return Some(showers);
        }
        let possible = above(POSSIBLE);
        let (first, last) = (possible.first(), possible.last());
        match first.zip(last).map(|(first, last)| first.start..last.end) {
            Some(run) if run.len() <= LONG_H => self.starting(&run),
            Some(run) => self.showers(&run),
            None => window(POSSIBLE),
        }
    }

    /// Every waking hour left in the day is likely to be wet.
    fn all_day(&self, run: &Range<usize>) -> Option<Lead> {
        let first = run.clone().find_map(|hour| self.slots.get(hour).filter(|slot| slot.awake))?;
        let day = local_day(self.scene.clock, first.at);
        let is_in_day = |slot: &Slot<'_>| slot.awake && day.contains(slot.at);
        let from = self.slots.iter().position(is_in_day)?;
        let hours = from..self.slots.iter().rposition(is_in_day)? + 1;
        if hours.len() < ALL_DAY_H || !hours.clone().all(|hour| self.is_above(LIKELY, hour)) {
            return None;
        }
        let odds = self.rain.at_least(&hours)?;
        let say = Say::WetAllDay { day: first.at, chance: odds.chance.into() };
        Some(Lead { say, odds: Some(self.rain_in(&hours, odds)), until: Some(day.to) })
    }

    /// It is probably raining now, it stops within a few hours, and it stays dry for the rest of the look.
    fn easing(&self, run: &Range<usize>) -> Option<Lead> {
        if run.start != 0 {
            return None;
        }
        let (peak, highest) = self.peak(run)?;
        let falls_to = |share: f64| {
            (peak..self.look.end).find(|hour| self.in_hour(*hour).is_some_and(|p| p.get() < share * highest))
        };
        let ends = at_least_two_hours(falls_to(SURE)?..falls_to(DOUBTFUL)?);
        let rest = ends.end..self.look.end;
        let stays_dry = rest.is_empty() || shown(self.rain.at_most(&rest)?.chance) <= POSSIBLE;
        let is_soon = ends.end <= LONG_H;
        let ends = self.rain.between(&ends);
        (stays_dry && is_soon).then_some(Lead {
            say: Say::RainEasing { ends },
            odds: None,
            until: Some(ends.to),
        })
    }

    /// Rain with a start. It is as wide as the hourly odds are unsure: from the first hour that has a fifth of the
    /// peak chance to the first that has four fifths.
    fn starting(&self, run: &Range<usize>) -> Option<Lead> {
        let (peak, highest) = self.peak(run)?;
        let reaches = |share: f64| {
            let is_below = |hour: &usize| self.in_hour(*hour).is_none_or(|p| p.get() < share * highest);
            (0..peak).rev().find(is_below).map_or(0, |hour| hour + 1)
        };
        let earliest = reaches(DOUBTFUL);
        let sure = (earliest..=peak).find(|h| self.in_hour(*h).is_some_and(|p| p.get() >= SURE * highest))?;
        let starts = at_least_two_hours(earliest..sure + 1);
        if starts.len() > LONG_H && !self.is_steady(run) {
            return self.showers(&(starts.start..run.end));
        }
        let wet = starts.start..run.end.max(starts.end);
        let odds = self.rain.at_least(&wet)?;
        let (starts, chance) = (self.rain.between(&starts), odds.chance.into());
        // A window published for the night before can be likelier than any hour that people are awake.
        let is_likely = shown(odds.chance) > LIKELY;
        let say =
            if is_likely { Say::RainLikely { starts, chance } } else { Say::RainPossible { starts, chance } };
        Some(Lead { say, odds: Some(self.rain_in(&wet, odds)), until: Some(starts.to) })
    }

    fn is_steady(&self, run: &Range<usize>) -> bool {
        run.clone().any(|first| (first..first + STEADY_H).all(|hour| self.is_above(STEADY, hour)))
    }

    fn rain_in(&self, hours: &Range<usize>, odds: Odds) -> Backing {
        Backing { odds, of: ChanceOf::Rain, window: self.rain.between(hours) }
    }

    fn showers(&self, hours: &Range<usize>) -> Option<Lead> {
        let backing = self.rain_in(hours, self.rain.at_least(hours)?);
        let say = Say::Showers { window: backing.window, chance: backing.odds.chance.into() };
        Some(Lead { say, odds: Some(backing), until: Some(backing.window.to) })
    }

    /// The shortest published windows that are this likely to be wet: the wettest of them, and those before and after
    /// it with a shorter break than a window is long.
    fn window_above(&self, limit: u8, counts: impl Fn(usize) -> bool) -> Option<Lead> {
        let inside = self.rain.windows_inside(&self.look);
        let counts = |hour| counts(hour) && self.besides_snow(hour).is_none();
        let likely = inside.filter(|(hours, odds)| shown(odds.chance) > limit && hours.clone().all(counts));
        let mut likely: Vec<_> = likely.collect();
        let length = likely.iter().map(|(hours, _)| hours.len()).min()?;
        likely.retain(|(hours, _)| hours.len() == length);
        let (mut all, _) =
            likely.iter().cloned().reduce(|a, b| if b.1.chance > a.1.chance { b } else { a })?;
        let mut starts: Vec<usize> = likely.iter().map(|(hours, _)| hours.start).collect();
        starts.sort_unstable();
        for start in &starts {
            if (all.end..all.end + length).contains(start) {
                all.end = start + length;
            }
        }
        for start in starts.iter().rev() {
            if start + length <= all.start && all.start < start + 2 * length {
                all.start = *start;
            }
        }
        self.showers(&all)
    }

    /// The longest stretch from now that the odds call dry.
    fn dry(&self) -> Option<Lead> {
        let most = self.rain.at_most_from(0, waking_hours(self.slots, DRY_AWAKE_H));
        let is_dry = |odds: &Option<Odds>| odds.is_some_and(|odds| shown(odds.chance) <= POSSIBLE);
        let hours = most.iter().take_while(|odds| is_dry(odds)).count();
        let odds = most.get(hours.checked_sub(1)?).copied().flatten()?;
        let backing = self.rain_in(&(0..hours), odds);
        let until = backing.window.to;
        (hours >= MIN_DRY_H).then_some(Lead {
            say: Say::Dry { until },
            odds: Some(backing),
            until: Some(until),
        })
    }

    /// Nothing is likely, yet nobody can promise three dry hours: the wettest hour, with its small chance.
    fn least(&self) -> Option<Lead> {
        let (peak, _) = self.peak(&self.look)?;
        self.starting(&(peak..peak + 1))
    }

    fn is_above(&self, limit: u8, hour: usize) -> bool {
        self.in_hour(hour).is_some_and(|p| shown(p) > limit)
    }

    /// Chance of rain in one hour. The published one counts snow as the water in it. Where hardly any of it could fall
    /// as anything else, only the chance of that is left: the sentence about the snow says the rest.
    fn in_hour(&self, hour: usize) -> Option<Probability> {
        self.besides_snow(hour).or_else(|| self.rain.in_hour(hour))
    }

    /// The chance of anything but snow, in an hour that has next to none.
    fn besides_snow(&self, hour: usize) -> Option<Probability> {
        let hour = self.slots.get(hour)?.hour?;
        let (all, snow) = (hour.rain.as_ref()?.chance_of(MEASURABLE)?, hour.snow?);
        let rest = Probability::clamped(all.get() - snow.get())?;
        (snow.get() >= CAUTIOUS && shown(rest) <= POSSIBLE).then_some(rest)
    }

    /// The first hour with the highest chance.
    fn peak(&self, hours: &Range<usize>) -> Option<(usize, f64)> {
        let known = hours.clone().filter_map(|hour| Some((hour, self.in_hour(hour)?.get())));
        known.reduce(|a, b| if b.1 > a.1 { b } else { a })
    }
}

/// Shares of the peak chance at which rain has perhaps, and has surely, begun. Our judgement.
const DOUBTFUL: f64 = 0.2;
const SURE: f64 = 0.8;

/// Forecast starts are out by about an hour either way, so no range is tighter than that.
fn at_least_two_hours(hours: Range<usize>) -> Range<usize> {
    match hours.len() {
        0 | 1 if hours.start > 0 => hours.start - 1..hours.start + 1,
        0 | 1 => 0..2,
        _ => hours,
    }
}

/// How many hours from now hold this many waking ones.
fn waking_hours(slots: &[Slot<'_>], count: usize) -> usize {
    let last = slots.iter().enumerate().filter(|(_, slot)| slot.awake).nth(count.saturating_sub(1));
    last.map_or(slots.len(), |(i, _)| i + 1)
}
