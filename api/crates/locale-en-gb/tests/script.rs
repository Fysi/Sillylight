//! The whole script in one file for a person to read, and the rules of the voice checked on it.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{INPUTS, KINDS, London, kind, pct, span, utc, witty_at};
use sl_core::{
    Mood, Phrasebook, RainEvent, Say, UnixTime,
    say::{Context, speak},
    time::DAY,
};
use sl_locale_en_gb::EnGb;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

/// 9am on Tuesday 10 November 2026 at the Royal Observatory, Greenwich.
fn now() -> UnixTime {
    utc("2026-11-10T09:00:00Z")
}

/// At least one example of every fact, and of each form that reads differently. The numbers are made up.
fn examples() -> Vec<Say> {
    let today = utc("2026-11-10T15:00:00Z");
    let saturday = utc("2026-11-14T12:00:00Z");
    let tonight = utc("2026-11-11T03:00:00Z");
    let sunset = utc("2026-11-10T16:17:00Z");
    let radar_at = utc("2026-11-10T08:55:00Z");
    let few_hours = span("2026-11-10T14:00:00Z", "2026-11-10T17:00:00Z");
    let morning = span("2026-11-11T06:00:00Z", "2026-11-11T12:00:00Z");
    let overnight = span("2026-11-10T22:00:00Z", "2026-11-11T04:00:00Z");
    let under_way = span("2026-11-10T07:00:00Z", "2026-11-10T11:00:00Z");
    let hour = span("2026-11-10T14:00:00Z", "2026-11-10T15:00:00Z");
    let lit = span("2026-11-10T10:20:00Z", "2026-11-10T13:05:00Z");
    let covers = span("2026-11-14T12:00:00Z", "2026-11-14T18:00:00Z");
    // A gauge judges the usual amount of rain, and the radar another.
    let (gauge, radar) = (RainEvent::over(12), RainEvent { min_mm_e2: 50, period_h: 12 });
    let miss = |percent, rained, event, replayed| {
        let day = utc(if replayed { "2026-10-31T12:00:00Z" } else { "2026-11-05T12:00:00Z" });
        Say::WorstMiss { day, chance: pct(percent), event, rained, replayed }
    };
    let mut says = vec![
        Say::Dry { until: today },
        Say::Dry { until: utc("2026-11-11T00:00:00Z") },
        Say::RainLikely { starts: few_hours, chance: pct(80) },
        Say::RainLikely { starts: overnight, chance: pct(75) },
        Say::RainPossible { starts: morning, chance: pct(40) },
        Say::Showers { window: few_hours, chance: pct(70) },
        Say::Showers { window: under_way, chance: pct(70) },
        Say::Showers { window: few_hours, chance: pct(30) },
        Say::WetAllDay { day: today, chance: pct(95) },
        Say::RainEasing { ends: few_hours },
        Say::HeavyRain { window: few_hours, chance: Some(pct(20)) },
        Say::HeavyRain { window: few_hours, chance: None },
        Say::Snow { window: morning, chance: pct(60) },
        Say::Thunder { window: few_hours, chance: pct(30) },
        Say::StrongWind { gust_ms: 23.0, peak: today },
        Say::Fog { window: under_way, chance: Some(pct(45)) },
        Say::Fog { window: under_way, chance: None },
        Say::Ice { night: tonight, chance: pct(35) },
        Say::Heat { high_c: 31, day: today },
        Say::Cold { feels_c: 4, day: today },
        Say::Cold { feels_c: -6, day: saturday },
        Say::WarningInForce,
        Say::NoForecast,
        Say::Temperatures { low_c: 6, high_c: 12, day: today },
        Say::Temperatures { low_c: -2, high_c: 5, day: saturday },
        Say::Temperatures { low_c: 8, high_c: 8, day: today },
        Say::TrackRecord { chance: pct(70), happened: 34, of: 50 },
        Say::TrackRecord { chance: pct(70), happened: 0, of: 0 },
        Say::Disagreement { forecast: pct(70), outlook: pct(30), window: covers },
        Say::OldForecast { hours: 7 },
        Say::Uncalibrated,
        Say::WarningsUnchecked,
        Say::NoWarningsSource { issuer: "Met Office".into() },
        Say::WashingOut { hang: lit, dry_in_h: 2.6 },
        Say::WashingSlow { hang: lit, dry_in_h: 5.0 },
        Say::WashingIndoors,
        Say::WindscreenMaybe { morning: morning.from, chance: pct(10) },
        Say::WindscreenIcy { morning: morning.from, chance: pct(75) },
        Say::DriestHour { window: hour, chance: pct(10) },
        Say::NoDryHour { least_bad: hour, chance: pct(60) },
        Say::RainbowNow { bearing_deg: 315.0, top_deg: 29.0, radar_at },
        Say::RainbowUnlikely,
        Say::SunsetGood { at: sunset },
        Say::SunsetFair { at: sunset },
        Say::SunsetGrey { at: sunset },
        Say::FirstFrost { night: tonight, chance: pct(35) },
        Say::MomentTooFar { answer_from: utc("2026-12-11T12:00:00Z") },
        Say::MomentCount { dry: 13, of: 18, covers },
        Say::MomentCount { dry: 1, of: 1, covers },
        Say::MomentSettled { dry: true, dry_versions: 17, of: 18 },
        Say::MomentSettled { dry: false, dry_versions: 1, of: 18 },
        Say::MomentSettled { dry: true, dry_versions: 0, of: 0 },
        Say::MomentFlipped { dry: true, dry_versions: 12, of: 18 },
        Say::MomentFlipped { dry: false, dry_versions: 6, of: 18 },
        Say::MomentTossUp { dry_versions: 9, of: 18 },
        Say::MomentTossUp { dry_versions: 0, of: 0 },
        Say::MomentFinal { dry: pct(80) },
        Say::MomentChance { dry: pct(70) },
        Say::MomentCollecting,
        Say::Score { right: 37, of: 41, undecided: 0 },
        Say::Score { right: 8, of: 10, undecided: 3 },
        Say::Score { right: 10, of: 10, undecided: 1 },
        Say::Score { right: 0, of: 0, undecided: 0 },
        Say::TooEarlyToScore { right: 3, of: 4, undecided: 0 },
        Say::TooEarlyToScore { right: 3, of: 4, undecided: 2 },
        Say::TooEarlyToScore { right: 1, of: 1, undecided: 1 },
        Say::TooEarlyToScore { right: 0, of: 0, undecided: 0 },
        miss(10, true, gauge, false),
        miss(90, false, gauge, false),
        miss(10, true, radar, false),
        miss(90, false, radar, false),
        miss(10, true, gauge, true),
        miss(90, false, gauge, true),
        miss(10, true, radar, true),
        miss(90, false, radar, true),
        Say::NoMisses { days: 14 },
        Say::NoMisses { days: 0 },
        Say::SunToday { window: lit },
        Say::NoSunOn { day: today },
        Say::NoSunOn { day: saturday },
        Say::SunReturns { earliest: utc("2027-02-03T12:00:00Z"), latest: utc("2027-02-09T12:00:00Z") },
        Say::SunLeaves { earliest: utc("2026-11-28T12:00:00Z"), latest: utc("2026-12-02T12:00:00Z") },
        Say::SunNeverLeaves,
        Say::NoDirectSun,
        Say::BestSeat { window: lit },
        Say::ScanHasGaps { coverage_pct: 72 },
        Say::Overhead { height_m: 2.8 },
    ];
    says.extend(INPUTS.map(|input| Say::Missing { input }));
    says
}

fn plain(say: &Say) -> String {
    EnGb.plain(say, &witty_at(now(), &London))
}

fn witty(say: &Say) -> Vec<String> {
    EnGb.witty(say, &witty_at(now(), &London))
}

fn aside(say: &Say, line: &str) -> String {
    let rest = line.strip_prefix(&plain(say)).expect("the witty line starts with the whole fact");
    rest.strip_prefix(' ').expect("then a space").to_owned()
}

#[test]
fn every_fact_has_an_example() {
    let shown: BTreeSet<&str> = examples().iter().map(kind).collect();
    assert_eq!(shown, KINDS.iter().copied().collect());
}

/// Run `INSTA_UPDATE=always cargo test -p sl-locale-en-gb` to accept new words, then read them aloud.
#[test]
fn the_whole_script() {
    let mut script = String::from("Royal Observatory, Greenwich. 9am on Tuesday 10 November 2026.\n");
    let (mut last, mut told) = ("", Vec::new());
    for say in examples() {
        if kind(&say) != last {
            (last, told) = (kind(&say), Vec::new());
            write!(script, "\n{last}\n").unwrap();
        }
        writeln!(script, "  {}", plain(&say)).unwrap();
        let jokes: Vec<String> = witty(&say).iter().map(|line| aside(&say, line)).collect();
        if !jokes.is_empty() && jokes == told {
            writeln!(script, "    + as above").unwrap();
            continue;
        }
        for joke in &jokes {
            writeln!(script, "    + {joke}").unwrap();
        }
        told = jokes;
    }
    insta::assert_snapshot!(script);
}

#[test]
fn never_funny() {
    let serious = [
        "HeavyRain",
        "Snow",
        "Thunder",
        "StrongWind",
        "Fog",
        "Ice",
        "Heat",
        "WarningInForce",
        "WindscreenMaybe",
        "WindscreenIcy",
        "FirstFrost",
        "NoForecast",
        "OldForecast",
        "Uncalibrated",
        "Missing",
        "WarningsUnchecked",
        "NoWarningsSource",
        "ScanHasGaps",
    ];
    let mut most = BTreeMap::new();
    for say in examples() {
        let jokes = witty(&say).len();
        // Each has a day of its own in a cycle of 14.
        assert!(jokes == 0 || (3..=14).contains(&jokes), "{say:?}: {jokes}");
        let seen = most.entry(kind(&say)).or_insert(0);
        *seen = jokes.max(*seen);
    }
    let silent: BTreeSet<&str> =
        most.iter().filter(|(_, jokes)| **jokes == 0).map(|(kind, _)| *kind).collect();
    assert_eq!(silent, serious.into());
}

#[test]
fn temperatures_near_ice_or_heat_are_not_funny() {
    let day = now();
    let jokes = |low_c, high_c| witty(&Say::Temperatures { low_c, high_c, day }).len();
    assert!(jokes(4, 24) > 0);
    assert_eq!((jokes(3, 12), jokes(12, 25)), (0, 0));
    let cold = |feels_c| witty(&Say::Cold { feels_c, day }).len();
    assert!(cold(4) > 0);
    assert_eq!(cold(3), 0);
}

#[test]
fn nothing_to_count_is_not_funny() {
    for say in [
        Say::TrackRecord { chance: pct(70), happened: 0, of: 0 },
        Say::Score { right: 0, of: 0, undecided: 0 },
        Say::NoMisses { days: 0 },
        Say::MomentCount { dry: 0, of: 0, covers: span("2026-11-14T12:00:00Z", "2026-11-14T18:00:00Z") },
    ] {
        assert_eq!(witty(&say), Vec::<String>::new());
    }
}

#[test]
fn no_joke_is_told_about_two_facts() {
    let mut told: BTreeMap<String, &str> = BTreeMap::new();
    for say in examples() {
        for line in witty(&say) {
            let first = *told.entry(aside(&say, &line)).or_insert(kind(&say));
            assert_eq!(first, kind(&say), "{line}");
        }
    }
}

#[test]
fn never_written() {
    let banned = [
        // Anything a tired driver could take as clearance.
        "safe",
        "safely",
        "fine to drive",
        "roads are ok",
        "no need to worry",
        "nothing to worry about",
        "all clear",
        "will be fine",
        "drive",
        "driving",
        // Jargon.
        "precipitation",
        "ensemble",
        "percentile",
        "probability",
        "calibrated",
        "uncalibrated",
        "model",
        "models",
        // A brand account.
        "brits",
        "queue",
        "queues",
        "tea",
        "cuppa",
    ];
    for say in examples() {
        for line in witty(&say).into_iter().chain([plain(&say)]) {
            let words: Vec<&str> =
                line.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
            let words = format!(" {} ", words.join(" ").to_lowercase());
            for phrase in banned {
                assert!(!words.contains(&format!(" {phrase} ")), "{phrase}: {line}");
            }
            // No dashes, curly quotes or emoji.
            let typed = |c: char| c.is_ascii_alphanumeric() || " .,:%'-°".contains(c);
            assert!(line.chars().all(typed) && !line.contains(" - ") && !line.contains(".."), "{line}");
        }
    }
}

#[test]
fn a_windscreen_is_never_a_clearance() {
    let morning = utc("2026-11-11T05:00:00Z");
    for chance in (5..=95).step_by(5).map(pct) {
        for say in [Say::WindscreenMaybe { morning, chance }, Say::WindscreenIcy { morning, chance }] {
            let line = plain(&say);
            assert!(
                line.contains(&format!("{}% chance", chance.percent()))
                    && line.contains("tomorrow morning")
                    && line.contains("roads"),
                "{line}"
            );
        }
    }
}

#[test]
fn a_warning_is_pointed_at_and_not_graded() {
    let line = plain(&Say::WarningInForce).to_lowercase();
    for word in ["yellow", "amber", "red ", "severe", "danger", "minor", "met office"] {
        assert!(!line.contains(word), "{word}: {line}");
    }
}

#[test]
fn the_mood_decides_and_no_line_comes_back_within_a_fortnight() {
    for say in examples() {
        let said = |mood, day: i64| {
            let ctx = Context { now: now().plus(day * DAY), clock: &London, mood, salt: 7 };
            (speak(&EnGb, &say, &ctx), EnGb.plain(&say, &ctx))
        };
        let (hazard, fact) = said(Mood::Hazard, 0);
        assert_eq!(hazard.map(|line| line.text), (!say.reassures()).then_some(fact), "{say:?}");
        let (quiet, fact) = said(Mood::Plain, 0);
        assert_eq!(quiet.unwrap().text, fact);

        let mut told: BTreeMap<String, i64> = BTreeMap::new();
        for day in 0..60 {
            let (line, fact) = said(Mood::Witty, day);
            let line = line.unwrap();
            assert_eq!(line.plain, fact);
            let joke = line.text.strip_prefix(&fact).unwrap().to_owned();
            if let Some(before) = (!joke.is_empty()).then(|| told.insert(joke, day)).flatten() {
                assert!(day - before >= 14, "{} on days {before} and {day}", line.text);
            }
        }
        assert_eq!(told.len(), witty(&say).len(), "each joke gets its turn: {say:?}");
    }
}
