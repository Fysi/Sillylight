//! Which voice the screen uses, on both sides of every limit.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "these are tests")]

mod a_shared;

use a_shared::{at, calm, chance, change, exactly, no_warnings, scene, warnings, window};
use sl_core::{Hour, Mood, NearForecast, RainOdds, Spread, WarningStatus, Warnings};
use sl_engine::voice::{mood, official_first};

const NOON: &str = "2026-10-10T12:00:00Z";

type Edit = Box<dyn Fn(&mut Hour)>;

/// Spoils one hour in the afternoon, with the sun well up.
fn with_hour(edit: impl Fn(&mut Hour)) -> NearForecast {
    let mut near = calm(at(NOON));
    change(&mut near, 2..3, edit);
    near
}

fn mood_of(near: &NearForecast, warnings: &Warnings) -> Mood {
    mood(scene(NOON), Some(near), warnings, false)
}

/// A spread whose middle is harmless, so that only the percentile that should be read can trip a limit.
fn high(p90: f32) -> Option<Spread> {
    Some(Spread { p10: 5.0, p25: 5.0, p50: 5.0, p75: 5.0, p90 })
}

fn low(p10: f32, rest: f32) -> Option<Spread> {
    Some(Spread { p10, p25: rest, p50: rest, p75: rest, p90: rest })
}

/// The amount with a 1 in 10 chance is exactly `mm`.
fn one_in_ten(period_h: u8, mm: f32) -> Option<RainOdds> {
    RainOdds::new(period_h, vec![(0.1, 0.3), (0.25, 0.3), (mm, 0.1), (50.0, 0.0)])
}

/// Name, and four values: one that meets the limit, one just short of it, the last that is too close for jokes when
/// nobody checked the official warnings, and the first that is not.
fn limits() -> Vec<(&'static str, [Edit; 4])> {
    fn edits<T: Copy + 'static>(values: [T; 4], set: fn(&mut Hour, T)) -> [Edit; 4] {
        values.map(|value| Box::new(move |h: &mut Hour| set(h, value)) as Edit)
    }
    let ten_mm = |h: &mut Hour, p| h.rain = RainOdds::new(1, vec![(0.1, 0.3), (10.0, p), (50.0, 0.0)]);
    vec![
        // A 1 in 20 chance is half as far again from the median of 5 as the 90th percentile. Gusts reach 20 when
        // that is 15, and it feels like -8 when the 10th is -3.67.
        ("gusts of 20 m/s", edits([20.0, 19.9, 15.1, 14.9], |h, v| h.gust_ms = high(v))),
        ("feels like 30", edits([30.0, 29.9, 26.0, 25.9], |h, v| h.feels_c = high(v))),
        ("feels like -8", edits([-8.0, -7.9, -3.7, -3.6], |h, v| h.feels_c = low(v, 5.0))),
        ("10 mm in an hour", edits([0.101, 0.099, 0.051, 0.049], ten_mm)),
        ("snow at 10%", edits([0.10, 0.09, 0.051, 0.049], |h, v| h.snow = chance(v))),
        (
            "lightning in one of 18 versions",
            edits([0.055, 0.045, 0.026, 0.024], |h, v| h.lightning = chance(v)),
        ),
        ("visibility of 200 m", edits([199.0, 200.0, 999.0, 1000.0], |h, v| h.visibility_m = low(v, 9000.0))),
        // By day the ground is as cold as the air. At 0.734 °C the chance of freezing is 30%, and at 1.451 °C it is
        // 15%: 1.4 times 0.524 and 1.036, from tables of the normal distribution.
        ("ice at 30%", edits([0.72, 0.75, 1.44, 1.46], |h, v| h.temp_c = exactly(v))),
    ]
}

#[test]
fn every_limit_stops_the_jokes_and_nothing_short_of_it_does() {
    let clear = no_warnings(at(NOON));
    for (name, [met, short, ..]) in limits() {
        assert_eq!(mood_of(&with_hour(met), &clear), Mood::Hazard, "{name} is met");
        assert_eq!(mood_of(&with_hour(short), &clear), Mood::Witty, "{name} is not met");
    }
}

#[test]
fn without_a_warnings_source_jokes_need_a_margin() {
    let nobody_checks = warnings(WarningStatus::NotConfigured, None);
    for (name, [met, short, close, far]) in limits() {
        assert_eq!(mood_of(&with_hour(met), &nobody_checks), Mood::Hazard, "{name} is met");
        assert_eq!(mood_of(&with_hour(short), &nobody_checks), Mood::Plain, "just short of {name}");
        assert_eq!(mood_of(&with_hour(close), &nobody_checks), Mood::Plain, "{name} is close");
        assert_eq!(mood_of(&with_hour(far), &nobody_checks), Mood::Witty, "{name} is far off");
    }
}

#[test]
fn the_margin_is_as_wide_as_the_forecast_is_unsure() {
    let nobody_checks = warnings(WarningStatus::NotConfigured, None);
    // Both have a 1 in 10 chance of 18 m/s. By hand, 1 in 20 is for 19.5 in one and for 21 in the other.
    let gusts = |p50| Some(Spread { p10: 5.0, p25: 8.0, p50, p75: 16.0, p90: 18.0 });
    for (p50, expected) in [(15.0, Mood::Witty), (12.0, Mood::Plain)] {
        assert_eq!(mood_of(&with_hour(|h| h.gust_ms = gusts(p50)), &nobody_checks), expected, "{p50}");
    }
}

#[test]
fn a_heatwave_that_the_forecast_is_sure_of_is_not_funny() {
    let nobody_checks = warnings(WarningStatus::NotConfigured, None);
    // By hand, a chance of 1 in 20 is for 29.25, which is short of the limit.
    let hot =
        |h: &mut Hour| h.feels_c = Some(Spread { p10: 28.0, p25: 28.3, p50: 28.5, p75: 28.8, p90: 29.0 });
    assert_eq!(mood_of(&with_hour(hot), &nobody_checks), Mood::Plain);
}

#[test]
fn only_the_next_12_hours_need_the_margin() {
    // From 2am, both 11 and 12 hours ahead are in daylight, where the ground is as cold as the air.
    let night = "2026-10-10T02:00:00Z";
    let nobody_checks = warnings(WarningStatus::NotConfigured, None);
    let mood_with = |hour: usize, edit: &Edit| {
        let mut near = calm(at(night));
        change(&mut near, hour..hour + 1, edit);
        mood(scene(night), Some(&near), &nobody_checks, false)
    };
    for (name, [met, short, ..]) in limits() {
        assert_eq!(mood_with(11, &short), Mood::Plain, "just short of {name} in 11 hours");
        assert_eq!(mood_with(12, &short), Mood::Witty, "just short of {name} in 12 hours");
        assert_eq!(mood_with(12, &met), Mood::Hazard, "{name} is met in 12 hours");
    }
}

#[test]
fn a_wet_day_counts_even_when_no_hour_does() {
    let (clear, nobody_checks) = (no_warnings(at(NOON)), warnings(WarningStatus::NotConfigured, None));
    let with_day = |mm| {
        let mut near = calm(at(NOON));
        near.windows.push(window(at(NOON), 24, 0.0));
        near.windows[0].odds = one_in_ten(24, mm).unwrap();
        near
    };
    assert_eq!(mood_of(&with_day(30.01), &clear), Mood::Hazard);
    assert_eq!(mood_of(&with_day(29.9), &clear), Mood::Witty);
    assert_eq!(mood_of(&with_day(29.9), &nobody_checks), Mood::Plain);
    // By hand: with a 1 in 10 chance of 10 mm and none of 50, 30 mm has a chance of 1 in 20.
    assert_eq!(mood_of(&with_day(10.1), &nobody_checks), Mood::Plain);
    assert_eq!(mood_of(&with_day(9.9), &nobody_checks), Mood::Witty);
    // Half of the next 24 hours is enough for a day to count, and less is not.
    let and_a_soaking_from = |hours: i64| {
        let mut near = with_day(1.0);
        let from = at(NOON).plus(hours * sl_core::time::HOUR);
        near.windows
            .push(sl_core::WindowOdds { odds: one_in_ten(24, 31.0).unwrap(), ..window(from, 24, 0.0) });
        near
    };
    assert_eq!(mood_of(&and_a_soaking_from(12), &clear), Mood::Hazard);
    assert_eq!(mood_of(&and_a_soaking_from(13), &clear), Mood::Witty);

    // Without a published day, 24 hours that could each bring a little are added up.
    let with_hours = |mm| {
        let mut near = calm(at(NOON));
        change(&mut near, 0..24, |h| h.rain = one_in_ten(1, mm));
        near
    };
    assert_eq!(mood_of(&with_hours(1.26), &clear), Mood::Hazard);
    assert_eq!(mood_of(&with_hours(1.24), &clear), Mood::Witty);
    // A dry day that starts 12 hours from now says nothing about the hours before it.
    let mut soaked_first = calm(at(NOON));
    change(&mut soaked_first, 0..12, |h| h.rain = one_in_ten(1, 2.6));
    soaked_first.windows.push(window(at("2026-10-11T00:00:00Z"), 24, 0.0));
    assert_eq!(mood_of(&soaked_first, &clear), Mood::Hazard);
    soaked_first.windows.push(window(at(NOON), 24, 0.0));
    assert_eq!(mood_of(&soaked_first, &clear), Mood::Witty, "the published day is wetter than none of it");
}

#[test]
fn rain_amounts_that_stop_short_rule_nothing_out() {
    let clear = no_warnings(at(NOON));
    let up_to = |mm, p| with_hour(move |h| h.rain = RainOdds::new(1, vec![(0.1, 0.9), (mm, p)]));
    assert_eq!(mood_of(&up_to(8.0, 0.11), &clear), Mood::Hazard, "it could be 8 mm or 80");
    assert_eq!(mood_of(&up_to(8.0, 0.09), &clear), Mood::Witty);
}

#[test]
fn the_amount_is_read_between_the_published_ones() {
    // The Met Office publishes 8 and 12 mm. By hand: 8 + 4 × (16 - 10) / (16 - 5) = 10.2 mm has a 1 in 10 chance, and
    // with 14% for 8 mm it is 9.8 mm.
    let mood = |p| {
        mood_of(
            &with_hour(move |h| h.rain = RainOdds::new(1, vec![(0.1, 0.9), (8.0, p), (12.0, 0.05)])),
            &no_warnings(at(NOON)),
        )
    };
    assert_eq!(mood(0.16), Mood::Hazard);
    assert_eq!(mood(0.14), Mood::Witty);
}

#[test]
fn only_the_next_24_hours_count() {
    let clear = no_warnings(at(NOON));
    for (hour, expected) in [(0, Mood::Hazard), (23, Mood::Hazard), (24, Mood::Witty)] {
        let mut near = calm(at(NOON));
        change(&mut near, hour..hour + 1, |h| h.gust_ms = exactly(25.0));
        assert_eq!(mood_of(&near, &clear), expected, "gusts {hour} hours ahead");
    }
}

#[test]
fn anything_needed_to_rule_out_a_hazard_must_be_there() {
    let clear = no_warnings(at(NOON));
    let gone: [(&str, a_shared::Edit); 7] = [
        ("temperature", |h| h.temp_c = None),
        ("feels like", |h| h.feels_c = None),
        ("rain", |h| h.rain = None),
        ("snow", |h| h.snow = None),
        ("lightning", |h| h.lightning = None),
        ("gusts", |h| h.gust_ms = None),
        ("visibility", |h| h.visibility_m = None),
    ];
    for (name, remove) in gone {
        assert_eq!(mood_of(&with_hour(remove), &clear), Mood::Hazard, "no {name}");
        let mut later = calm(at(NOON));
        change(&mut later, 24..72, remove);
        assert_eq!(mood_of(&later, &clear), Mood::Witty, "no {name} after the first day");
    }
    let mut hole = calm(at(NOON));
    hole.hours.remove(5);
    assert_eq!(mood_of(&hole, &clear), Mood::Hazard, "a whole hour is missing");
    assert_eq!(mood(scene(NOON), None, &clear, false), Mood::Hazard, "no forecast at all");
}

#[test]
fn what_was_true_at_the_start_of_this_hour_need_not_be_known() {
    let clear = no_warnings(at("2026-10-10T12:30:00Z"));
    let now = scene("2026-10-10T12:30:00Z");
    let mut near = calm(now.now);
    change(&mut near, 0..1, |h| (h.visibility_m, h.feels_c, h.temp_c) = (None, None, None));
    assert_eq!(mood(now, Some(&near), &clear, false), Mood::Witty);
    change(&mut near, 0..1, |h| h.visibility_m = exactly(150.0));
    assert_eq!(mood(now, Some(&near), &clear, false), Mood::Hazard, "fog half an hour ago is still fog");
    change(&mut near, 0..1, |h| (h.visibility_m, h.lightning) = (None, None));
    assert_eq!(mood(now, Some(&near), &clear, false), Mood::Hazard, "lightning covers the hour we are in");
}

#[test]
fn clear_and_calm_nights_freeze_the_ground_before_the_air() {
    // 3 °C at midnight. A separate Python version of the formula puts the ground at -0.16 °C under a clear, still
    // sky (54% likely to freeze) and at 2.68 °C under low cloud (3%).
    let night = |cloud| {
        let mut near = calm(at(NOON));
        change(&mut near, 12..13, |h| {
            h.temp_c = exactly(3.0);
            h.humidity = exactly(0.85);
            h.wind_ms = exactly(0.5);
            (h.cloud, h.low_cloud) = (exactly(cloud), exactly(cloud));
        });
        near
    };
    let clear = no_warnings(at(NOON));
    assert_eq!(mood_of(&night(0.0), &clear), Mood::Hazard);
    assert_eq!(mood_of(&night(1.0), &clear), Mood::Witty);

    let mut unknown_sky = night(1.0);
    change(&mut unknown_sky, 12..13, |h| (h.cloud, h.low_cloud) = (None, None));
    assert_eq!(mood_of(&unknown_sky, &clear), Mood::Hazard, "3 °C can freeze, depending on the sky");
    let mut warm = calm(at(NOON));
    change(&mut warm, 0..72, |h| (h.cloud, h.humidity, h.wind_ms) = (None, None, None));
    assert_eq!(mood_of(&warm, &clear), Mood::Witty, "12 °C cannot, so the sky does not matter");
}

#[test]
fn an_official_warning_wins_whatever_the_status_says() {
    let near = calm(at(NOON));
    let statuses =
        [WarningStatus::NotConfigured, WarningStatus::Clear, WarningStatus::Active, WarningStatus::Stale];
    for status in statuses {
        let titled =
            Warnings { active: vec!["Yellow warning of wind".into()], ..warnings(status, Some(at(NOON))) };
        assert_eq!(mood_of(&near, &titled), Mood::Hazard, "{status:?}");
        assert_eq!(mood(scene(NOON), Some(&near), &titled, true), Mood::Hazard, "{status:?} and plain");
    }
    let untitled = warnings(WarningStatus::Active, Some(at(NOON)));
    assert_eq!(mood_of(&near, &untitled), Mood::Hazard);
}

#[test]
fn old_checks_and_the_user_silence_jokes() {
    let near = calm(at(NOON));
    let checked = |status, when| mood_of(&near, &warnings(status, when));
    assert_eq!(checked(WarningStatus::Clear, Some(at("2026-10-10T11:50:01Z"))), Mood::Witty);
    assert_eq!(checked(WarningStatus::Clear, Some(at("2026-10-10T11:50:00Z"))), Mood::Plain);
    assert_eq!(checked(WarningStatus::Clear, None), Mood::Plain);
    assert_eq!(checked(WarningStatus::Stale, Some(at(NOON))), Mood::Plain);
    assert_eq!(mood(scene(NOON), Some(&near), &no_warnings(at(NOON)), true), Mood::Plain);
}

#[test]
fn the_official_warnings_go_first_when_it_is_severe_and_not_for_a_breeze() {
    // A day that meets the limit for `Hazard` and stops short of severe, and one that does not.
    let severe: [(&str, [Edit; 2]); 7] = {
        fn pair<T: Copy + 'static>(short: T, severe: T, set: fn(&mut Hour, T)) -> [Edit; 2] {
            [short, severe].map(|value| Box::new(move |h: &mut Hour| set(h, value)) as Edit)
        }
        [
            ("gusts of 60 mph", pair(26.7, 26.9, |h, v| h.gust_ms = high(v))),
            ("20 mm in an hour", pair(19.9, 20.1, |h, v| h.rain = one_in_ten(1, v))),
            ("snow at 50%", pair(0.49, 0.50, |h, v| h.snow = chance(v))),
            ("lightning at 30%", pair(0.29, 0.30, |h, v| h.lightning = chance(v))),
            ("visibility of 50 m", pair(51.0, 50.0, |h, v| h.visibility_m = low(v, 9000.0))),
            ("feels like 35", pair(34.9, 35.0, |h, v| h.feels_c = high(v))),
            ("feels like -15", pair(-14.9, -15.0, |h, v| h.feels_c = low(v, 5.0))),
        ]
    };
    let clear = no_warnings(at(NOON));
    let first = |near: &NearForecast| official_first(scene(NOON), Some(near), &clear);
    assert!(!first(&calm(at(NOON))));
    for (name, [short, severe]) in severe {
        let short = with_hour(short);
        assert_eq!(mood_of(&short, &clear), Mood::Hazard, "short of {name}");
        assert!(!first(&short), "short of {name}");
        assert!(first(&with_hour(severe)), "{name}");
    }
    assert!(!first(&with_hour(|h| h.temp_c = exactly(-3.0))), "a night when the ground freezes for certain");
    for (mm, expected) in [(49.0, false), (51.0, true)] {
        let mut near = calm(at(NOON));
        let odds = RainOdds::new(24, vec![(0.1, 0.9), (mm, 0.1), (80.0, 0.0)]).unwrap();
        near.windows.push(sl_core::WindowOdds { odds, ..window(at(NOON), 24, 0.0) });
        assert_eq!(first(&near), expected, "{mm} mm in a day");
    }
}

#[test]
fn the_official_warnings_go_first_when_nobody_can_tell() {
    let clear = no_warnings(at(NOON));
    let near = calm(at(NOON));
    let first = |near: &NearForecast, warnings: &Warnings| official_first(scene(NOON), Some(near), warnings);
    assert!(official_first(scene(NOON), None, &clear), "no forecast");
    assert!(first(&with_hour(|h| h.gust_ms = None), &clear), "it could be a storm");
    assert!(!first(&with_hour(|h| h.temp_c = None), &clear), "it could be no worse than ice");
    // The link stands beside every forecast. That nobody looked is no reason to shout every day of the year.
    assert!(!first(&near, &warnings(WarningStatus::NotConfigured, None)));
    assert!(!first(&near, &warnings(WarningStatus::Stale, None)));
    let titled =
        Warnings { active: vec!["Yellow warning of wind".into()], ..warnings(WarningStatus::Stale, None) };
    assert!(first(&near, &titled), "from the last good check");
}
