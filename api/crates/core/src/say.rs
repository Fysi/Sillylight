//! What the product can say. The engine picks a fact; a locale crate finds the words.
//!
//! Adding a fact here makes every locale fail to compile until it has words for it.

use crate::{
    Between, Chance, Input, RainEvent, UnixTime,
    time::{Civil, DAY},
};
use serde::{Deserialize, Serialize};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    mem::discriminant,
};

/// How the whole screen speaks.
///
/// - `witty`: the fact first, then perhaps a joke.
/// - `plain`: the same facts, no jokes.
/// - `hazard`: something here could hurt someone, or too much is missing to rule that out. No jokes, and nothing that
///   reassures.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    Witty,
    Plain,
    Hazard,
}

/// Local time for a region, without a time zone database.
pub trait LocalClock: Send + Sync {
    /// Seconds ahead of UTC at `t`, daylight saving included.
    fn offset_secs(&self, t: UnixTime) -> i64;

    fn local(&self, t: UnixTime) -> Civil {
        t.plus(self.offset_secs(t)).civil()
    }

    /// Whole local days since 1970, for "today" and "tomorrow".
    fn local_day(&self, t: UnixTime) -> i64 {
        t.plus(self.offset_secs(t)).0.div_euclid(DAY)
    }

    /// Midnight at the start of the local day that holds `t`.
    fn midnight(&self, t: UnixTime) -> UnixTime {
        let start = UnixTime(self.local_day(t) * DAY);
        // The offset at midnight can differ from the one at `t`.
        start.plus(-self.offset_secs(start.plus(-self.offset_secs(t))))
    }
}

/// A fact, ready for words. A `chance` is of the bad thing happening; a `dry` chance is of it staying dry.
#[derive(Debug, Clone, PartialEq)]
pub enum Say {
    // The headline: one of these leads the forecast.
    Dry {
        until: UnixTime,
    },
    RainLikely {
        starts: Between,
        chance: Chance,
    },
    RainPossible {
        starts: Between,
        chance: Chance,
    },
    /// On and off, with no one start worth naming.
    Showers {
        window: Between,
        chance: Chance,
    },
    WetAllDay {
        day: UnixTime,
        chance: Chance,
    },
    RainEasing {
        ends: Between,
    },
    /// Here and in `Fog`, no chance means that the source does not say how likely it is.
    HeavyRain {
        window: Between,
        chance: Option<Chance>,
    },
    Snow {
        window: Between,
        chance: Chance,
    },
    Thunder {
        window: Between,
        chance: Chance,
    },
    StrongWind {
        gust_ms: f32,
        peak: UnixTime,
    },
    Fog {
        window: Between,
        chance: Option<Chance>,
    },
    /// `night` is a moment inside the night, morning or afternoon meant, not midnight of its date.
    Ice {
        night: UnixTime,
        chance: Chance,
    },
    Heat {
        high_c: i16,
        day: UnixTime,
    },
    Cold {
        feels_c: i16,
        day: UnixTime,
    },
    /// There is an official warning. Points at it and grades nothing.
    WarningInForce,
    NoForecast,

    // Beside the headline.
    Temperatures {
        low_c: i16,
        high_c: i16,
        day: UnixTime,
    },
    /// "When we say 70%, it rains 7 times in 10."
    TrackRecord {
        chance: Chance,
        happened: u32,
        of: u32,
    },
    /// Two forecasts of the same rain in the same hours, side by side.
    Disagreement {
        forecast: Chance,
        outlook: Chance,
        window: Between,
    },
    OldForecast {
        hours: u32,
    },
    Uncalibrated,
    Missing {
        input: Input,
    },
    /// The check for official warnings failed or is too old.
    WarningsUnchecked,
    /// There is nowhere to check yet. The `issuer` has them.
    NoWarningsSource {
        issuer: String,
    },

    // Answers.
    WashingOut {
        hang: Between,
        dry_in_h: f32,
    },
    WashingSlow {
        hang: Between,
        dry_in_h: f32,
    },
    WashingIndoors,
    /// Always with its number, however small: there is no all-clear. `morning` is a moment inside the one meant.
    WindscreenMaybe {
        morning: UnixTime,
        chance: Chance,
    },
    WindscreenIcy {
        morning: UnixTime,
        chance: Chance,
    },
    /// The first of the driest hours. Others may be just as dry.
    DriestHour {
        window: Between,
        chance: Chance,
    },
    NoDryHour {
        least_bad: Between,
        chance: Chance,
    },

    // Sky.
    RainbowNow {
        bearing_deg: f32,
        top_deg: f32,
        radar_at: UnixTime,
    },
    RainbowUnlikely,
    SunsetGood {
        at: UnixTime,
    },
    SunsetFair {
        at: UnixTime,
    },
    SunsetGrey {
        at: UnixTime,
    },
    /// `night` is a moment inside the night meant, from midday to midday.
    FirstFrost {
        night: UnixTime,
        chance: Chance,
    },

    // Moments.
    MomentTooFar {
        answer_from: UnixTime,
    },
    /// `covers` can be longer than the time asked about, so the words name it.
    MomentCount {
        dry: u32,
        of: u32,
        covers: Between,
    },
    /// Here and below, `of` is 0 when there were no versions to count.
    MomentSettled {
        dry: bool,
        dry_versions: u32,
        of: u32,
    },
    MomentFlipped {
        dry: bool,
        dry_versions: u32,
        of: u32,
    },
    MomentTossUp {
        dry_versions: u32,
        of: u32,
    },
    MomentFinal {
        dry: Chance,
    },
    /// A published chance with no versions to count.
    MomentChance {
        dry: Chance,
    },
    /// The versions were asked for and are not all here yet.
    MomentCollecting,

    // Receipts.
    Score {
        right: u32,
        of: u32,
        /// More firm calls that nobody could judge. `of` does not have them.
        undecided: u32,
    },
    TooEarlyToScore {
        right: u32,
        of: u32,
        undecided: u32,
    },
    /// The worst recent miss. Shown first, never hidden.
    WorstMiss {
        day: UnixTime,
        /// Of `event`, which depends on who judged it. The chances in the forecast are of 0.2 mm.
        chance: Chance,
        event: RainEvent,
        rained: bool,
        /// From an archived forecast scored afterwards, not from one that we showed anybody.
        replayed: bool,
    },
    NoMisses {
        days: u32,
    },

    // Your Patch.
    SunToday {
        window: Between,
    },
    NoSunOn {
        day: UnixTime,
    },
    SunReturns {
        earliest: UnixTime,
        latest: UnixTime,
    },
    SunLeaves {
        earliest: UnixTime,
        latest: UnixTime,
    },
    SunNeverLeaves,
    /// Not on any day of the year.
    NoDirectSun,
    BestSeat {
        window: Between,
    },
    /// Gaps count as open sky, so the sun hours may be too kind.
    ScanHasGaps {
        coverage_pct: u8,
    },
    /// The scan saw something above this spot: a roof, a tree or a parked van.
    Overhead {
        height_m: f32,
    },
}

/// A chance this low reads as "you'll be fine". Our judgement.
const LOW_CHANCE_PCT: u8 = 20;

impl Say {
    /// Whether it could make someone feel safe. These are left out when the mood is [`Mood::Hazard`].
    pub const fn reassures(&self) -> bool {
        match self {
            Self::Dry { .. }
            | Self::RainEasing { .. }
            | Self::WashingOut { .. }
            | Self::WashingSlow { .. }
            | Self::DriestHour { .. }
            | Self::BestSeat { .. }
            | Self::SunsetGood { .. }
            | Self::RainbowNow { .. } => true,
            Self::WindscreenMaybe { chance, .. } => chance.percent() <= LOW_CHANCE_PCT,
            _ => false,
        }
    }
}

/// What the words depend on besides the fact.
#[derive(Clone, Copy)]
pub struct Context<'a> {
    pub now: UnixTime,
    pub clock: &'a dyn LocalClock,
    pub mood: Mood,
    /// Varies the joke between places. Use something coarse, such as the cell.
    pub salt: u32,
}

/// Words for one language, by hand.
pub trait Phrasebook: Send + Sync {
    /// BCP 47 tag, such as `en-GB`.
    fn locale(&self) -> &'static str;
    /// The fact and nothing else.
    fn plain(&self, say: &Say, ctx: &Context<'_>) -> String;
    /// The same fact first, then the joke. Empty for anything that should not be joked about.
    fn witty(&self, say: &Say, ctx: &Context<'_>) -> Vec<String>;
}

/// A finished sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// What to show.
    pub text: String,
    /// The same without the joke. Equal to `text` when there is none.
    pub plain: String,
}

/// Days before the same joke can come round again.
const JOKE_CYCLE_DAYS: usize = 14;

/// Finds the words, or `None` when saying it would reassure someone during a hazard.
pub fn speak(book: &dyn Phrasebook, say: &Say, ctx: &Context<'_>) -> Option<Line> {
    if ctx.mood == Mood::Hazard && say.reassures() {
        return None;
    }
    let plain = book.plain(say, ctx);
    let joke = (ctx.mood == Mood::Witty).then(|| {
        let jokes = book.witty(say, ctx);
        let day = u64::try_from(ctx.clock.local_day(ctx.now)).unwrap_or(0);
        let cycle = jokes.len().max(JOKE_CYCLE_DAYS) as u64;
        let turn = day.wrapping_add(ctx.salt.into()).wrapping_add(kind_number(say) % cycle) % cycle;
        jokes.into_iter().nth(usize::try_from(turn).ok()?)
    });
    Some(Line { text: joke.flatten().unwrap_or_else(|| plain.clone()), plain })
}

/// The same for every fact of one kind. It spreads the jokes on a screen over the fortnight, where otherwise all of
/// them would fall on the same few days.
fn kind_number(say: &Say) -> u64 {
    let mut hasher = DefaultHasher::new();
    discriminant(say).hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Summer;
    impl LocalClock for Summer {
        fn offset_secs(&self, _: UnixTime) -> i64 {
            3600
        }
    }

    struct Book(usize);
    impl Phrasebook for Book {
        fn locale(&self) -> &'static str {
            "test"
        }
        fn plain(&self, _: &Say, _: &Context<'_>) -> String {
            "plain".into()
        }
        fn witty(&self, _: &Say, _: &Context<'_>) -> Vec<String> {
            (0..self.0).map(|n| format!("joke {n}")).collect()
        }
    }

    fn line(jokes: usize, mood: Mood, day: i64, say: &Say) -> Option<Line> {
        let ctx = Context { now: UnixTime(day * DAY), clock: &Summer, mood, salt: 3 };
        speak(&Book(jokes), say, &ctx)
    }

    #[test]
    fn no_joke_comes_back_within_a_fortnight() {
        for jokes in [1, 3, 14, 20] {
            let said: Vec<String> = (0..60)
                .map(|d| line(jokes, Mood::Witty, 20_000 + d, &Say::NoForecast).unwrap().text)
                .collect();
            for (i, text) in said.iter().enumerate().filter(|(_, t)| *t != "plain") {
                assert!(!said.iter().skip(i + 1).take(13).any(|later| later == text), "{jokes} {i}");
            }
            assert!(said.iter().any(|t| t != "plain"));
        }
    }

    #[test]
    fn the_jokes_on_one_screen_are_spread_over_the_fortnight() {
        let (at, chance) = (UnixTime(0), Chance::try_from(70).unwrap());
        let screen = [
            Say::Dry { until: at },
            Say::Temperatures { low_c: 8, high_c: 12, day: at },
            Say::DriestHour { window: Between::new(at, at.plus(3600)), chance },
            Say::WashingIndoors,
            Say::SunsetFair { at },
            Say::Score { right: 8, of: 10, undecided: 0 },
        ];
        let funny_days = |says: &[Say]| {
            let is_joke = |d: i64, say| line(4, Mood::Witty, 20_000 + d, say).unwrap().text != "plain";
            (0..14).filter(|d| says.iter().any(|say| is_joke(*d, say))).count()
        };
        assert_eq!(funny_days(&screen[..1]), 4);
        assert!(funny_days(&screen) >= 8, "{}", funny_days(&screen));
    }

    #[test]
    fn hazards_silence_jokes_and_comfort() {
        let frost = |pct: u8| Say::WindscreenMaybe { morning: UnixTime(0), chance: pct.try_into().unwrap() };
        assert_eq!(line(9, Mood::Hazard, 1, &frost(5)), None);
        assert_eq!(line(9, Mood::Hazard, 1, &frost(40)).unwrap().text, "plain");
        assert_eq!(line(9, Mood::Hazard, 1, &Say::WarningInForce).unwrap().text, "plain");
        assert_eq!(line(9, Mood::Plain, 1, &frost(5)).unwrap().text, "plain");
    }

    #[test]
    fn local_midnight_follows_the_offset() {
        let t = UnixTime::parse("2026-07-01T23:30:00Z").unwrap();
        assert_eq!(Summer.midnight(t).rfc3339(), "2026-07-01T23:00:00Z");
    }
}
