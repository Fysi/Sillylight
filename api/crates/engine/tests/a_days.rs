//! Local calendar days: their length, their numbers and the sun.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "these are tests")]

mod a_shared;

use a_shared::{at, calm, change, exactly, no_warnings, scene, window};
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
    assert_eq!(spring, [march(27, 24), march(28, 23), march(29, 24), march(30, 24)]);
    let autumn: Vec<_> = days("2026-10-23T23:00:00Z").iter().map(shape).collect();
    let october = |d: u8, h| (format!("2026-10-{d}"), h);
    assert_eq!(autumn, [october(24, 24), october(25, 25), october(26, 24)]);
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
    let part = days_in(scene("2026-10-25T09:00:00Z"), &calm(at("2026-10-25T09:00:00Z")));
    assert_eq!(part[0].low_c, None, "the night is not in the forecast any more");
}

#[test]
fn rain_comes_from_a_window_for_exactly_that_day() {
    let start = "2026-10-09T23:00:00Z";
    let mut near = calm(at(start));
    near.windows.push(window(at(start).plus(HOUR), 24, 0.9));
    near.windows.push(window(at(start), 12, 0.8));
    assert_eq!(days_in(scene(start), &near)[0].rain, None, "none of these is the day");
    near.windows.push(window(at(start), 24, 0.6));
    let shown = days_in(scene(start), &near)[0].rain.map(sl_core::Chance::percent);
    assert_eq!(shown, Some(60));

    let short_day = "2027-03-28T00:00:00Z";
    let mut near = calm(at(short_day));
    near.windows.push(window(at(short_day), 24, 0.6));
    assert_eq!(days_in(scene(short_day), &near)[0].rain, None, "that window ends on Monday");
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
