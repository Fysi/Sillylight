//! What the published odds say about rain over a stretch of hours.
//!
//! Hours next to each other share their weather, so their chances are never multiplied. Two things hold whatever
//! the weather does: a stretch is at least as likely to be wet as any part of it, and a rainy hour in it is at most
//! as likely as the sum of the parts that cover it. The highest hourly chance alone says too little: on 25 December
//! 2026, where the Met Office gave 20 to 35% for 12 hours, the wettest single hour had 6% at the median site.

use crate::near_hours::Slot;
use sl_core::{
    Between, Chance, Hour, NearForecast, Probability, RainEvent, UnixTime, WindowOdds, time::HOUR,
};
use std::ops::Range;

/// A chance of rain and what exactly it is a chance of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Odds {
    pub chance: Probability,
    /// `None` for a sum of published chances. There is no score to compare such a number with.
    pub event: Option<RainEvent>,
}

impl Odds {
    fn higher(self, other: Self) -> Self {
        if other.chance > self.chance { other } else { self }
    }
}

/// In percent as people see it, for limits: a chance that reads the same must be treated the same.
pub fn shown(p: Probability) -> u8 {
    Chance::from(p).percent()
}

/// Published odds, counted in hours from the first slot.
pub struct Rain {
    start: UnixTime,
    hours: Vec<Option<Probability>>,
    windows: Vec<(Range<i64>, Odds)>,
}

impl Rain {
    pub fn new(near: &NearForecast, slots: &[Slot<'_>]) -> Self {
        let start = slots.first().map_or(UnixTime(0), |slot| slot.at);
        let end = i64::try_from(slots.len()).unwrap_or(0);
        let window = |w: &WindowOdds| {
            let event = RainEvent::over(w.odds.period_h);
            let (from, to) = (w.window.from.since(start), w.window.to.since(start));
            let whole_hours =
                from.rem_euclid(HOUR) == 0 && to.saturating_sub(from) == i64::from(event.period_h) * HOUR;
            let range = from.div_euclid(HOUR)..to.div_euclid(HOUR);
            let is_ahead = whole_hours && !range.is_empty() && range.end > 0 && range.start < end;
            let chance = w.odds.chance_of(event).filter(|_| is_ahead)?;
            Some((range, Odds { chance, event: Some(event) }))
        };
        Self {
            start,
            hours: slots.iter().map(|slot| slot.hour.and_then(Hour::rain_chance)).collect(),
            windows: near.windows.iter().filter_map(window).collect(),
        }
    }

    pub fn between(&self, hours: &Range<usize>) -> Between {
        let time = |hour| self.start.plus(i64::try_from(hour).unwrap_or(0).saturating_mul(HOUR));
        Between::new(time(hours.start), time(hours.end))
    }

    /// Chance of rain in one hour.
    pub fn in_hour(&self, hour: usize) -> Option<Probability> {
        self.hours.get(hour).copied().flatten()
    }

    /// The highest chance published for anything inside the stretch. It is at least this likely to rain in it.
    pub fn at_least(&self, stretch: &Range<usize>) -> Option<Odds> {
        let hourly = |chance: &Probability| Odds { chance: *chance, event: Some(RainEvent::HOURLY) };
        let hours = self.hours.iter().take(stretch.end).skip(stretch.start).flatten().map(hourly);
        // The longest window comes first, so that it wins when several say the same.
        let mut windows: Vec<(Range<usize>, Odds)> = self.windows_inside(stretch).collect();
        windows.sort_by_key(|(hours, _)| std::cmp::Reverse(hours.len()));
        windows.into_iter().map(|(_, odds)| odds).chain(hours).reduce(Odds::higher)
    }

    /// Published windows that start and end within the stretch.
    pub fn windows_inside(&self, stretch: &Range<usize>) -> impl Iterator<Item = (Range<usize>, Odds)> {
        let hours = self.windows.iter().filter_map(|(w, odds)| Some((index(w.start)?..index(w.end)?, *odds)));
        hours.filter(|(w, _)| w.start >= stretch.start && w.end <= stretch.end)
    }

    /// The most that the published odds allow for the stretch. `None` when they leave part of it out.
    pub fn at_most(&self, stretch: &Range<usize>) -> Option<Odds> {
        self.at_most_from(stretch.start, stretch.len()).pop().flatten()
    }

    /// [`Rain::at_most`] for the first hour from `start`, the first two hours, and so on.
    pub fn at_most_from(&self, start: usize, hours: usize) -> Vec<Option<Odds>> {
        let sums = self.smallest_sums(start, hours);
        let ends = (start + 1)..=(start + hours);
        let raise = |end, sum: Odds| self.at_least(&(start..end)).map_or(sum, |least| sum.higher(least));
        ends.zip(sums).map(|(end, sum)| sum.map(|sum| raise(end, sum))).collect()
    }

    /// The smallest sum of published chances that covers the first hour from `start`, the first two, and so on.
    fn smallest_sums(&self, start: usize, hours: usize) -> Vec<Option<Odds>> {
        let mut sums: Vec<Option<Odds>> = Vec::with_capacity(hours);
        for covered in 0..hours {
            // Whatever covers this hour starts at `from` or before; the hours up to `from` were covered earlier.
            let with = |from: usize, last: Odds| -> Option<Odds> {
                let Some(before) = from.checked_sub(1) else { return Some(last) };
                let sum = sums.get(before).copied().flatten()?.chance.get() + last.chance.get();
                Some(Odds { chance: Probability::clamped(sum)?, event: None })
            };
            let hour = self
                .in_hour(start + covered)
                .and_then(|chance| with(covered, Odds { chance, event: Some(RainEvent::HOURLY) }));
            let windows = self.windows.iter().filter_map(|(w, odds)| {
                let covers =
                    index(w.end) > Some(start + covered) && w.start <= i64::try_from(start + covered).ok()?;
                let from = index(w.start).unwrap_or(0).saturating_sub(start);
                covers.then(|| with(from, *odds)).flatten()
            });
            sums.push(windows.chain(hour).reduce(|a, b| if b.chance < a.chance { b } else { a }));
        }
        sums
    }
}

/// `None` for an hour before the start.
fn index(hour: i64) -> Option<usize> {
    usize::try_from(hour).ok()
}
