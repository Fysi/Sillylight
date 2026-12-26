//! The first days: one sentence, how sure, and what stands beside it.

use crate::{
    Scene,
    near_dangers::dangers,
    near_days::{days, temperatures},
    near_headline::{Backing, Lead, leads},
    near_hours::local_day,
    receipts,
    voice::relied_on_until,
};
use sl_core::{
    Between, Chance, ChanceOf, Input, Mood, NearForecast, Outlook, OutlookPart, RainEvent, Receipts, Say,
    UnixTime, WarningStatus, Warnings, time::HOUR,
};

/// What leads the forecast screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Brief {
    /// Never one that [`Say::reassures`] when the mood is `Hazard`: it would not be said, and the forecast would
    /// have no first line on the day it matters most. A dry day under a warning leads with
    /// [`Say::WarningInForce`].
    pub headline: Say,
    /// The chance behind the headline, when it has one.
    pub chance: Option<HeadlineChance>,
    /// How calls like this one turned out. Only from enough days.
    pub track_record: Option<Say>,
    /// Shown under it, most useful first: what is missing, how old it is, that nobody checked for warnings.
    pub beside: Vec<Say>,
    pub days: Vec<Day>,
    /// When these words stop being true: the end of what the headline is about, the next local midnight or the
    /// moment the warnings check gets too old, whichever comes first.
    pub valid_until: UnixTime,
}

/// What a chance is of, and when. A dry headline still has the chance of rain in the hours it calls dry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadlineChance {
    pub chance: Chance,
    pub of: ChanceOf,
    pub window: Between,
}

/// One local calendar day. The numbers for today are for what is left of it, the current hour included. A number is
/// there only if the source covers all of that.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    /// Local date, `2026-12-25`.
    pub date: String,
    pub from: UnixTime,
    pub to: UnixTime,
    pub low_c: Option<i16>,
    pub high_c: Option<i16>,
    /// From the source's own windows, never worked out from hourly chances. For today, the highest chance published
    /// for any part of what is left.
    pub rain: Option<Chance>,
    /// The highest chance of snow in any one hour, so the chance for the day is at least this.
    pub snow: Option<Chance>,
    /// `None` when the sun does not rise or set that day.
    pub sunrise: Option<UnixTime>,
    pub sunset: Option<UnixTime>,
}

/// The near forecast is made every hour, so one from this long ago means that something broke.
const OLD_ISSUE_S: i64 = 6 * HOUR;
/// Some of its inputs come only every 6 hours and take a few more to arrive.
const OLD_INPUT_S: i64 = 12 * HOUR;
/// The global models run at least twice a day. Beside WeatherNext 3 an open run stays in use until it is up to 28 hours
/// old, see rule 3 in `docs/design.md`.
const OLD_OUTLOOK_S: i64 = 30 * HOUR;

/// `mood` is what [`crate::voice::mood`] said for the same inputs.
pub fn brief(
    scene: Scene<'_>,
    near: &NearForecast,
    warnings: &Warnings,
    mood: Mood,
    receipts: Option<&Receipts>,
) -> Brief {
    let found = dangers(scene, near);
    let (headline, others) = leads(scene, near, &found, warnings, mood);
    let mut beside: Vec<Say> = others.into_iter().map(|lead| lead.say).collect();
    beside.extend(caveats(scene, near, &found.unknown, warnings));
    beside.extend(temperatures(scene, near));
    beside.retain(|say| *say != headline.say);
    Brief {
        chance: headline.odds.map(|Backing { odds, of, window }| HeadlineChance {
            chance: odds.chance.into(),
            of,
            window,
        }),
        track_record: receipts
            .zip(headline.odds)
            .and_then(|(r, behind)| receipts::track_record(r, behind.odds)),
        beside,
        days: days(scene, near),
        valid_until: valid_until(scene, &headline, warnings),
        headline: headline.say,
    }
}

/// What makes the forecast worth less than it looks, most useful first.
fn caveats(scene: Scene<'_>, near: &NearForecast, unknown: &[Input], warnings: &Warnings) -> Vec<Say> {
    let mut said: Vec<Say> = Vec::new();
    for input in unknown.iter().chain(&near.missing) {
        let missing = Say::Missing { input: *input };
        if !said.contains(&missing) {
            said.push(missing);
        }
    }
    if is_old(scene, near) {
        let hours = u32::try_from(scene.now.since(near.oldest_at) / HOUR).unwrap_or(0);
        said.push(Say::OldForecast { hours });
    }
    if !near.calibrated {
        said.push(Say::Uncalibrated);
    }
    if warnings.status == WarningStatus::NotConfigured {
        said.push(Say::NoWarningsSource { issuer: warnings.issuer.clone() });
    } else if relied_on_until(warnings, scene.now).is_none() {
        said.push(Say::WarningsUnchecked);
    }
    said
}

fn is_old(scene: Scene<'_>, near: &NearForecast) -> bool {
    scene.now.since(near.issued_at) > OLD_ISSUE_S || scene.now.since(near.oldest_at) > OLD_INPUT_S
}

fn valid_until(scene: Scene<'_>, headline: &Lead, warnings: &Warnings) -> UnixTime {
    let midnight = local_day(scene.clock, scene.now).to;
    let ends = [headline.until, relied_on_until(warnings, scene.now)];
    ends.into_iter().flatten().filter(|end| *end > scene.now).fold(midnight, UnixTime::min)
}

/// Chances this many points apart are worth pointing out. An undecided chance moves by less than 23 points in six
/// hours of new runs 9 times in 10 (measured on the Met Office's MOGREPS-UK, December 2026).
const MATTERS: u8 = 30;

/// Says so when the global models see a different day from the region's own forecast. The two chances must be for
/// the same rain event and the same hours. They sit side by side and are never averaged. Silent when either is
/// old, since then they differ for the wrong reason.
pub fn second_opinion(scene: Scene<'_>, near: &NearForecast, outlook: &Outlook) -> Option<Say> {
    if is_old(scene, near) || scene.now.since(outlook.issued_at) > OLD_OUTLOOK_S {
        return None;
    }
    let differing = outlook.parts.iter().filter(|part| part.window.from >= scene.now).filter_map(|part| {
        let (forecast, outlook) = (near_chance(near, part)?, part.rain?);
        let gap = forecast.percent().abs_diff(outlook.percent());
        (gap >= MATTERS).then_some((gap, Say::Disagreement { forecast, outlook, window: part.window }))
    });
    differing.reduce(|a, b| if b.0 > a.0 { b } else { a }).map(|(_, say)| say)
}

/// The region's own chance of the event that the outlook is about, for exactly the same hours.
fn near_chance(near: &NearForecast, part: &OutlookPart) -> Option<Chance> {
    let hours = i64::from(RainEvent::SIX_HOURS.period_h) * HOUR;
    let mut same = near.windows.iter().filter(|w| w.window == part.window && w.window.seconds() == hours);
    same.find_map(|w| w.odds.chance_of(RainEvent::SIX_HOURS)).map(Chance::from)
}
