//! Local calendar days: their length, their numbers and the sun.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "these are tests")]

mod a_shared;

use a_shared::{at, calm, chance, change, exactly, hourly, no_warnings, scene, window};
use sl_core::{Cell, Mood, NearForecast, UnixTime, time::HOUR};
use sl_engine::{
    Scene,
    forecast::{Day, brief},
};

fn days_in(scene: Scene<'_>, near: &NearForecast) -> Vec<Day> {
    brief(scene, near, &no_warnings(scene.now), Mood::Plain, None).days
}

/// A forecast from the start of a local day, and the days in it.
fn days(midnight: &str) -> Vec<Day> {
    days_in(scene(midnight), &calm(at(midnight)))
}

#[test]
fn days_have_23_24_or_25_hours() {
    let shape = |day: &Day| (day.date.clone(), (day.to.0 - day.from.0) / HOUR);
    let spring: Vec<_> = days("2027-03-27T00:00:00Z").iter().map(shape).collect();
    let march = |d: u8, h| (format!("2027-03-{d}"), h);
    assert_eq!(spring, [march(27, 24), march(28, 23), march(29, 24)]);
    let autumn: Vec<_> = days("2026-10-23T23:00:00Z").iter().map(shape).collect();
    let october = |d: u8, h| (format!("2026-10-{d}"), h);
    assert_eq!(autumn, [october(24, 24), october(25, 25)]);
    let joined = |days: &[Day]| days.windows(2).all(|pair| pair[0].to == pair[1].from);
    assert!(joined(&days("2027-03-27T00:00:00Z")) && joined(&days("2026-10-23T23:00:00Z")));
}

#[test]
fn a_temperature_needs_every_hour_of_its_day() {
    // Sunday has 25 hours, and the coldest is the last.
    let start = "2026-10-24T23:00:00Z";
    let mut near = calm(at(start));
    change(&mut near, 24..25, |h| h.temp_c = exactly(-1.6));
    change(&mut near, 13..14, |h| h.temp_c = exactly(15.5));
    let sunday = &days_in(scene(start), &near)[0];
    assert_eq!((sunday.low_c, sunday.high_c), (Some(-2), Some(16)));

    change(&mut near, 5..6, |h| h.temp_c = None);
    let sunday = &days_in(scene(start), &near)[0];
    assert_eq!((sunday.low_c, sunday.high_c), (None, None), "an hour is missing");

    let monday = &days_in(scene(start), &near)[1];
    assert_eq!((monday.low_c, monday.high_c), (Some(12), Some(12)));
}

#[test]
fn the_snow_of_a_day_is_that_of_its_likeliest_hour_and_needs_every_hour() {
    let start = "2026-10-24T23:00:00Z";
    let mut near = calm(at(start));
    change(&mut near, 6..9, |h| h.snow = chance(0.21));
    change(&mut near, 24..25, |h| h.snow = chance(0.58));
    let snow = |near: &NearForecast| {
        let days = days_in(scene(start), near);
        [0, 1].map(|day: usize| days[day].snow.map(sl_core::Chance::percent))
    };
    assert_eq!(snow(&near), [Some(60), Some(5)], "the last of the 25 hours of Sunday");
    change(&mut near, 12..13, |h| h.snow = None);
    assert_eq!(snow(&near), [None, Some(5)], "an hour is missing");
}

#[test]
fn today_is_what_is_left_of_it() {
    let now = "2026-10-10T14:40:00Z";
    let mut near = calm(at("2026-10-10T12:00:00Z"));
    change(&mut near, 0..1, |h| (h.temp_c, h.rain) = (exactly(30.0), hourly(0.9)));
    change(&mut near, 2..3, |h| h.temp_c = exactly(16.0));
    change(&mut near, 3..11, |h| h.rain = hourly(0.1));
    change(&mut near, 12..13, |h| h.temp_c = exactly(-3.0));
    near.windows =
        vec![window(at("2026-10-10T17:00:00Z"), 6, 0.35), window(at("2026-10-10T12:00:00Z"), 6, 0.95)];
    let today = &days_in(scene(now), &near)[0];
    assert_eq!((today.low_c, today.high_c), (Some(12), Some(16)), "from 2pm to midnight");
    assert_eq!(today.rain.map(sl_core::Chance::percent), Some(35), "the six hours from noon are half over");

    change(&mut near, 5..6, |h| (h.temp_c, h.rain) = (None, None));
    near.windows.clear();
    let today = &days_in(scene(now), &near)[0];
    assert_eq!((today.low_c, today.high_c, today.rain), (None, None, None), "an hour is missing");
}

#[test]
fn the_list_of_days_ends_with_the_last_that_has_a_number() {
    let start = "2026-10-09T23:00:00Z";
    let count = |hours: usize| {
        let mut near = calm(at(start));
        near.hours.truncate(hours);
        days_in(scene(start), &near).len()
    };
    assert_eq!((count(72), count(71), count(48), count(1)), (3, 2, 2, 1));
}

#[test]
fn rain_comes_from_a_window_for_exactly_that_day() {
    let (now, day) = ("2026-10-08T23:00:00Z", at("2026-10-09T23:00:00Z"));
    let mut near = calm(at(now));
    let rain = |near: &NearForecast| days_in(scene(now), near)[1].rain.map(sl_core::Chance::percent);
    near.windows = vec![window(day.plus(HOUR), 24, 0.9), window(day, 12, 0.8)];
    assert_eq!(rain(&near), None, "none of these is the day");
    near.windows.push(window(day, 24, 0.6));
    assert_eq!(rain(&near), Some(60));

    let (now, short_day) = ("2027-03-27T00:00:00Z", at("2027-03-28T00:00:00Z"));
    let mut near = calm(at(now));
    near.windows = vec![window(short_day, 24, 0.6)];
    assert_eq!(days_in(scene(now), &near)[1].rain, None, "that window ends on Monday");
}

/// Expected times from PyEphem, which has its own theory of the sun (VSOP87): the centre of the disc 50 arc minutes
/// below the horizon, as the US Naval Observatory defines it.
#[test]
fn sunrise_and_sunset_match_another_program() {
    let close = |ours: Option<UnixTime>, theirs: &str| {
        let ours = ours.unwrap();
        assert!(ours.since(at(theirs)).abs() <= 20, "{} is not {theirs}", ours.rfc3339());
    };
    let cases = [
        ("2026-12-25T00:00:00Z", "2026-12-25T08:04:45Z", "2026-12-25T15:55:23Z"),
        ("2027-03-28T00:00:00Z", "2027-03-28T05:45:12Z", "2027-03-28T18:26:04Z"),
        ("2026-10-24T23:00:00Z", "2026-10-25T06:41:04Z", "2026-10-25T16:46:18Z"),
        ("2026-06-20T23:00:00Z", "2026-06-21T03:42:44Z", "2026-06-21T20:20:53Z"),
    ];
    for (midnight, rise, set) in cases {
        let day = &days(midnight)[0];
        close(day.sunrise, rise);
        close(day.sunset, set);
    }
}

#[test]
fn a_polar_night_has_no_sunrise() {
    let now = at("2026-12-25T00:00:00Z");
    let longyearbyen =
        Scene { cell: Cell::parse("78.22", "15.65").unwrap(), ..scene("2026-12-25T00:00:00Z") };
    let day = &days_in(longyearbyen, &calm(now))[0];
    assert_eq!((day.sunrise, day.sunset), (None, None));
}
