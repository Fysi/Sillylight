//! What the product can say. The engine picks a fact; a locale crate finds the words.
//!
//! Adding a fact here makes every locale fail to compile until it has words for it.

use crate::{
    Between, Chance, Input, UnixTime,
    time::{Civil, DAY},
};
use serde::{Deserialize, Serialize};

/// How the whole screen speaks.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    Witty,
    /// Same facts, no jokes.
    Plain,
    /// Something here could hurt someone. No jokes, and nothing that reassures.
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

/// A fact, ready for words.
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
    HeavyRain {
        window: Between,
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
    },
    Ice {
        night: UnixTime,
    },
    Heat {
        high_c: i16,
        day: UnixTime,
    },
    Cold {
        feels_c: i16,
        day: UnixTime,
    },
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
    Disagreement {
        forecast: Chance,
        outlook: Chance,
        day: UnixTime,
    },
    OldForecast {
        hours: u32,
    },
    Uncalibrated,
    Missing {
        input: Input,
    },
    WarningsUnchecked,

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
    WindscreenClear,
    WindscreenMaybe {
        chance: Chance,
    },
    WindscreenIcy {
        chance: Chance,
    },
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
    FirstFrost {
        night: UnixTime,
        chance: Chance,
    },

    // Moments.
    MomentTooFar {
        answer_from: UnixTime,
    },
    MomentCount {
        dry: u32,
        of: u32,
    },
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
        chance: Chance,
    },

    // Receipts.
    Score {
        right: u32,
        of: u32,
    },
    TooEarlyToScore {
        right: u32,
        of: u32,
    },
    /// The worst recent miss. Shown first, never hidden.
    WorstMiss {
        day: UnixTime,
        chance: Chance,
        rained: bool,
    },
    NoMisses {
        days: u32,
    },

    // Your Patch.
    SunToday {
        window: Between,
    },
    NoSunToday,
    SunReturns {
        earliest: UnixTime,
        latest: UnixTime,
    },
    SunNeverLeaves,
    BestSeat {
        window: Between,
    },
}

impl Say {
    /// Whether it could make someone feel safe. These are left out when the mood is [`Mood::Hazard`].
    pub const fn reassures(&self) -> bool {
        matches!(
            self,
            Self::Dry { .. }
                | Self::RainEasing { .. }
                | Self::WashingOut { .. }
                | Self::WashingSlow { .. }
                | Self::WindscreenClear
                | Self::DriestHour { .. }
                | Self::BestSeat { .. }
                | Self::SunsetGood { .. }
                | Self::RainbowNow { .. }
        )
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
        let day = usize::try_from(ctx.clock.local_day(ctx.now)).unwrap_or(0);
        let turn = day.wrapping_add(ctx.salt as usize) % jokes.len().max(JOKE_CYCLE_DAYS);
        jokes.into_iter().nth(turn)
    });
    Some(Line { text: joke.flatten().unwrap_or_else(|| plain.clone()), plain })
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
    fn hazards_silence_jokes_and_comfort() {
        assert_eq!(line(9, Mood::Hazard, 1, &Say::WindscreenClear), None);
        assert_eq!(line(9, Mood::Hazard, 1, &Say::NoForecast).unwrap().text, "plain");
        assert_eq!(line(9, Mood::Plain, 1, &Say::WindscreenClear).unwrap().text, "plain");
    }

    #[test]
    fn local_midnight_follows_the_offset() {
        let t = UnixTime::parse("2026-07-01T23:30:00Z").unwrap();
        assert_eq!(Summer.midnight(t).rfc3339(), "2026-07-01T23:00:00Z");
    }
}
