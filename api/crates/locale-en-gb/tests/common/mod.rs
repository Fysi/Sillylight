//! A London clock, and one of every fact.
#![allow(dead_code, reason = "each test file uses its own part")]

use sl_core::{
    Between, Chance, Input, LocalClock, Mood, Phrasebook, RainEvent, Say, UnixTime, say::Context, time::HOUR,
};
use sl_locale_en_gb::EnGb;

pub struct London;

impl LocalClock for London {
    fn offset_secs(&self, t: UnixTime) -> i64 {
        // gov.uk/when-do-the-clocks-change
        let summers = [
            ("2026-03-29T01:00:00Z", "2026-10-25T01:00:00Z"),
            ("2027-03-28T01:00:00Z", "2027-10-31T01:00:00Z"),
        ];
        if summers.iter().any(|(from, to)| utc(from) <= t && t < utc(to)) { HOUR } else { 0 }
    }
}

pub fn utc(text: &str) -> UnixTime {
    UnixTime::parse(text).unwrap()
}

/// From one time to another, both UTC.
pub fn span(from: &str, to: &str) -> Between {
    Between::new(utc(from), utc(to))
}

pub fn pct(percent: u8) -> Chance {
    percent.try_into().unwrap()
}

pub fn witty_at(now: UnixTime, clock: &dyn LocalClock) -> Context<'_> {
    Context { now, clock, mood: Mood::Witty, salt: 0 }
}

/// The plain sentence in London at a UTC time.
pub fn plain(now: &str, say: Say) -> String {
    EnGb.plain(&say, &witty_at(utc(now), &London))
}

macro_rules! kinds {
    ($($kind:ident)+) => {
        /// The name of every fact there is.
        pub const KINDS: &[&str] = &[$(stringify!($kind)),+];

        /// Does not compile until a new fact is in the list below, and then tests ask for examples of it.
        pub fn kind(say: &Say) -> &'static str {
            match say {
                $(Say::$kind { .. } => stringify!($kind),)+
            }
        }
    };
}

kinds! {
    Dry RainLikely RainPossible Showers WetAllDay RainEasing HeavyRain Snow Thunder StrongWind Fog Ice Heat Cold
    WarningInForce NoForecast Temperatures TrackRecord Disagreement OldForecast Uncalibrated Missing
    WarningsUnchecked NoWarningsSource WashingOut WashingSlow WashingIndoors WindscreenMaybe WindscreenIcy DriestHour NoDryHour
    RainbowNow RainbowUnlikely SunsetGood SunsetFair SunsetGrey FirstFrost MomentTooFar MomentCount
    MomentSettled MomentFlipped MomentTossUp MomentFinal MomentChance MomentCollecting Score TooEarlyToScore WorstMiss NoMisses
    SunToday NoSunOn SunReturns SunLeaves SunNeverLeaves NoDirectSun BestSeat ScanHasGaps Overhead
}

/// What one of each fact can be made from.
#[derive(Debug, Clone)]
pub struct Material {
    pub t: UnixTime,
    pub b: Between,
    pub c: Chance,
    pub d: Chance,
    pub n: u32,
    pub of: u32,
    pub x: f32,
    pub y: f32,
    pub low: i16,
    pub high: i16,
    pub pct: u8,
    pub yes: bool,
    pub input: Input,
}

pub fn one_of_each(m: &Material) -> Vec<Say> {
    let Material { t, b, c, d, n, of, x, y, low, high, pct, yes, input } = *m;
    let rain = RainEvent { min_mm_e2: pct.into(), period_h: 12 };
    // A place has receipts for 15 days at most.
    let undecided = n % 16;
    vec![
        Say::Dry { until: t },
        Say::RainLikely { starts: b, chance: c },
        Say::RainPossible { starts: b, chance: c },
        Say::Showers { window: b, chance: c },
        Say::WetAllDay { day: t, chance: c },
        Say::RainEasing { ends: b },
        Say::HeavyRain { window: b, chance: yes.then_some(c) },
        Say::Snow { window: b, chance: c },
        Say::Thunder { window: b, chance: c },
        Say::StrongWind { gust_ms: x, peak: t },
        Say::Fog { window: b, chance: yes.then_some(c) },
        Say::Ice { night: t, chance: c },
        Say::Heat { high_c: high, day: t },
        Say::Cold { feels_c: low, day: t },
        Say::WarningInForce,
        Say::NoForecast,
        Say::Temperatures { low_c: low, high_c: high, day: t },
        Say::TrackRecord { chance: c, happened: n, of },
        Say::Disagreement { forecast: c, outlook: d, window: b },
        Say::OldForecast { hours: n },
        Say::Uncalibrated,
        Say::Missing { input },
        Say::WarningsUnchecked,
        Say::NoWarningsSource { issuer: "Met Office".into() },
        Say::WashingOut { hang: b, dry_in_h: x },
        Say::WashingSlow { hang: b, dry_in_h: x },
        Say::WashingIndoors,
        Say::WindscreenMaybe { morning: t, chance: c },
        Say::WindscreenIcy { morning: t, chance: c },
        Say::DriestHour { window: b, chance: c },
        Say::NoDryHour { least_bad: b, chance: c },
        Say::RainbowNow { bearing_deg: x, top_deg: y, radar_at: t },
        Say::RainbowUnlikely,
        Say::SunsetGood { at: t },
        Say::SunsetFair { at: t },
        Say::SunsetGrey { at: t },
        Say::FirstFrost { night: t, chance: c },
        Say::MomentTooFar { answer_from: t },
        Say::MomentCount { dry: n, of, covers: b },
        Say::MomentSettled { dry: yes, dry_versions: n, of },
        Say::MomentFlipped { dry: yes, dry_versions: n, of },
        Say::MomentTossUp { dry_versions: n, of },
        Say::MomentFinal { dry: c },
        Say::MomentChance { dry: c },
        Say::MomentCollecting,
        Say::Score { right: n, of, undecided },
        Say::TooEarlyToScore { right: n, of, undecided },
        Say::WorstMiss { day: t, chance: c, event: rain, rained: yes, replayed: n % 2 == 1 },
        Say::NoMisses { days: n },
        Say::SunToday { window: b },
        Say::NoSunOn { day: t },
        Say::SunReturns { earliest: b.from, latest: b.to },
        Say::SunLeaves { earliest: b.from, latest: b.to },
        Say::SunNeverLeaves,
        Say::NoDirectSun,
        Say::BestSeat { window: b },
        Say::ScanHasGaps { coverage_pct: pct },
        Say::Overhead { height_m: x },
    ]
}

pub const INPUTS: [Input; 19] = [
    Input::Temperature,
    Input::FeelsLike,
    Input::Rain,
    Input::Snow,
    Input::Lightning,
    Input::Wind,
    Input::Gusts,
    Input::WindDirection,
    Input::Humidity,
    Input::Cloud,
    Input::Visibility,
    Input::Pressure,
    Input::Uv,
    Input::Radiation,
    Input::Radar,
    Input::Warnings,
    Input::Outlook,
    Input::Versions,
    Input::Patch,
];
