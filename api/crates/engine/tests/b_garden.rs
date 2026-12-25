//! Sun and shade in a patch, against scenes with a known answer.
//!
//! Expected times and dates come from JPL's DE421 ephemeris through Skyfield 1.55, a calculation of its own with
//! the skyline as a formula and a sample every minute. Ours has one every five.

#![allow(
    clippy::unwrap_used,
    reason = "helpers outside #[test] functions, which clippy.toml does not exempt"
)]

mod b_common;

use b_common::{Point, at_greenwich, between, hours_from, near, patch, spread, t};
use proptest::prelude::*;
use sl_core::{Between, Hour, NearForecast, Patch, Say, UnixTime, time::DAY, time::MINUTE};
use sl_engine::garden::{GardenDay, Season, garden};

/// Degrees above level of a long wall, 10 m high and 10 m due south: 45 straight ahead, less to the sides.
fn wall(bearing: f64) -> f64 {
    (-bearing.to_radians().cos()).max(0.0).atan().to_degrees()
}

fn open(_: f64) -> f64 {
    0.0
}

fn day_at(date: &str, patch: &Patch) -> GardenDay {
    let noon = format!("{date}T12:00:00Z");
    garden(at_greenwich(&noon), patch, t(&noon), None).unwrap()
}

/// Both ends to within one step.
fn assert_windows(found: &[Between], expected: &[Between]) {
    let close = |a: UnixTime, b: UnixTime| a.since(b).abs() <= 5 * MINUTE;
    let same = found.len() == expected.len()
        && found.iter().zip(expected).all(|(f, e)| close(f.from, e.from) && close(f.to, e.to));
    assert!(same, "found {found:?}\nexpected {expected:?}");
}

fn assert_near_date(found: UnixTime, date: &str) {
    let expected = t(&format!("{date}T00:00:00Z"));
    assert!(found.since(expected).abs() <= DAY + 60 * MINUTE, "{} is not about {date}", found.rfc3339());
}

#[test]
fn a_wall_due_south_shades_as_geometry_says() {
    assert!((wall(180.0) - 45.0).abs() < 1e-9);
    let behind_wall = patch(&[((0.0, 0.0), &wall)]);
    let lit = |date| day_at(date, &behind_wall).windows;
    assert_windows(&lit("2026-12-25"), &[]);
    // Below 45 degrees at noon, but the sun comes up and goes down behind the wall's ends.
    let spring = [between("2027-03-30", "05:42", "08:26"), between("2027-03-30", "15:38", "18:28")];
    assert_windows(&lit("2027-03-30"), &spring);
    // 50 degrees at noon, and steeper than the wall all day.
    assert_windows(&lit("2027-04-20"), &[between("2027-04-20", "04:56", "19:03")]);
}

#[test]
fn an_open_field_has_sun_all_day_even_when_the_clocks_change() {
    let field = patch(&[((0.0, 0.0), &open)]);
    for (date, midnight, hours, sun) in [
        ("2026-12-25", "2026-12-25T00:00:00Z", 24, ("08:07", "15:53")),
        ("2027-03-28", "2027-03-28T00:00:00Z", 23, ("05:47", "18:24")),
        ("2027-06-21", "2027-06-20T23:00:00Z", 24, ("03:45", "20:19")),
        ("2027-10-31", "2027-10-30T23:00:00Z", 25, ("06:53", "16:34")),
    ] {
        let day = day_at(date, &field);
        assert_eq!(day.from, t(midnight), "{date}");
        assert_eq!(day.lit_pct.len(), hours * 12, "{date}");
        let expected = between(date, sun.0, sun.1);
        assert_windows(&day.windows, &[expected]);
        let window = day.windows[0];
        assert_eq!(day.lines[..2], [Say::SunToday { window }, Say::BestSeat { window }], "{date}");
        assert_eq!((day.season, day.lines.last()), (Season::AllYear, Some(&Say::SunNeverLeaves)));
        // Clock hours, none twice, and together as long as the window.
        assert!(day.hours.windows(2).all(|h| h[1].at.since(h[0].at) == 60 * MINUTE), "{date}");
        let minutes: i64 = day.hours.iter().map(|h| i64::from(h.lit_min)).sum();
        assert_eq!(minutes * MINUTE, window.seconds(), "{date}");
    }
}

#[test]
fn the_sun_comes_back_over_a_range_of_days_when_points_disagree() {
    // Roofs all round, 17, 19 and 21 degrees up. The noon sun is 15 degrees up at midwinter and 62 at midsummer.
    let garden = patch(&[((0.0, 0.0), &|_| 19.0), ((0.0, 2.0), &|_| 17.0), ((0.0, -2.0), &|_| 21.0)]);
    let (earliest, latest) = (t("2027-01-13T00:00:00Z"), t("2027-01-31T00:00:00Z"));
    let winter = day_at("2026-12-25", &garden);
    assert_eq!(winter.season, Season::Returns { earliest, latest });
    assert_eq!(winter.lines, [Say::NoSunOn { day: winter.from }, Say::SunReturns { earliest, latest }]);

    let (earliest, latest) = (t("2027-11-12T00:00:00Z"), t("2027-11-30T00:00:00Z"));
    let summer = day_at("2027-06-21", &garden);
    assert_eq!(summer.season, Season::Leaves { earliest, latest });
    assert_eq!(summer.lines.last(), Some(&Say::SunLeaves { earliest, latest }));

    // One point is back, which is a third of the patch. Then the question is when the rest loses it again.
    assert!(matches!(day_at("2027-01-14", &garden).season, Season::Leaves { .. }));
}

#[test]
fn the_sun_comes_back_over_a_wall_at_the_equinox() {
    let Season::Returns { earliest, latest } = day_at("2026-12-25", &patch(&[((0.0, 0.0), &wall)])).season
    else {
        panic!("a wall this high hides the winter sun");
    };
    assert_eq!(earliest, latest);
    assert_near_date(earliest, "2027-03-20");
}

/// Between two houses the sun shines for up to 14 minutes and 15 seconds a day all winter. That is under a quarter of
/// an hour on every day until 25 March, when it clears the roofs. Through a gap one degree wider it is never less than 15
/// minutes and 18 seconds. Both from DE421 again, in steps of 3 seconds.
#[test]
fn a_gap_between_houses_is_wide_enough_or_it_is_not() {
    let gap = |degrees: f64, middle: f64| {
        move |bearing: f64| {
            let aside = (bearing - middle + 180.0).rem_euclid(360.0) - 180.0;
            if aside.abs() < degrees / 2.0 { 0.0 } else { 40.0 }
        }
    };
    let (narrow, wide) = (gap(3.5, 180.0), gap(4.5, 180.0));
    let (narrow, wide) = (patch(&[((0.0, 0.0), &narrow)]), patch(&[((0.0, 0.0), &wide)]));
    let back = t("2027-03-25T00:00:00Z");
    for date in
        ["2026-11-10", "2026-11-25", "2026-12-10", "2026-12-25", "2026-12-26", "2027-01-10", "2027-02-10"]
    {
        let day = day_at(date, &narrow);
        assert_eq!(day.season, Season::Returns { earliest: back, latest: back }, "{date}");
        // Not together with an invitation to sit in it today.
        assert_eq!(day.lines, [Say::SunReturns { earliest: back, latest: back }], "{date}");
        assert_eq!(day_at(date, &wide).season, Season::AllYear, "{date}");
    }

    // As far south, where the noon sun is due north, with one edge of the gap at 0 degrees.
    let north = gap(4.5, 2.0);
    let cell = sl_core::Cell::parse("-51.48", "0").unwrap();
    let scene = sl_engine::Scene { cell, ..at_greenwich("2027-06-21T12:00:00Z") };
    let day = garden(scene, &patch(&[((0.0, 0.0), &north)]), scene.now, None).unwrap();
    assert_eq!(day.season, Season::AllYear);
}

/// The range is about this winter. One spot of these sees the sun only through a gap, which it crosses too fast from 11
/// March, and that is another matter.
#[test]
fn a_season_ends_when_the_patch_changes_back() {
    let slot = |bearing: f64| if (bearing - 180.0).abs() < 2.25 { 0.0 } else { 63.0 };
    let mut points: Vec<Point<'_>> = vec![((0.0, 0.0), &|_| 19.0); 7];
    points.push(((2.0, 2.0), &slot));
    let day = day_at("2027-06-21", &patch(&points));
    let leaves = t("2027-11-20T00:00:00Z");
    assert_eq!(day.season, Season::Leaves { earliest: leaves, latest: leaves });
}

/// One corner that keeps a gleam of winter sun must not hide the day it comes back to the rest.
#[test]
fn a_season_is_about_a_fair_share_of_the_patch() {
    let dark = |_: f64| 21.0;
    let mut points: Vec<Point<'_>> = vec![((0.0, 0.0), &dark); 9];
    points.push(((2.0, 2.0), &open));
    let garden = patch(&points);
    let day = day_at("2026-12-25", &garden);
    let back = t("2027-01-31T00:00:00Z");
    assert_eq!(day.season, Season::Returns { earliest: back, latest: back });
    assert_eq!(day.windows, []);
    let seat = day.best_seat.unwrap();
    assert_eq!((seat.east_m, seat.north_m), (2.0, 2.0));
    assert!(
        !day.lines.contains(&Say::NoSunOn { day: day.from }),
        "there is some, in the corner: {:?}",
        day.lines
    );

    // If the corner is all that ever gets sun, then its sun is what there is to talk about.
    let pit = |_: f64| 63.0;
    let mut points: Vec<Point<'_>> = vec![((0.0, 0.0), &pit); 9];
    points.push(((2.0, 2.0), &dark));
    assert_eq!(
        day_at("2026-12-25", &patch(&points)).season,
        Season::Returns { earliest: back, latest: back }
    );
}

#[test]
fn a_pit_never_gets_sun() {
    let day = day_at("2027-06-21", &patch(&[((0.0, 0.0), &|_| 63.0)]));
    assert_eq!((day.season, day.best_seat), (Season::Never, None));
    assert_eq!(day.lines, [Say::NoDirectSun]);
    assert!(day.hours.is_empty() && day.lit_pct.iter().all(|pct| *pct == 0));
}

#[test]
fn a_day_without_sun_is_named_whenever_it_is_asked_about() {
    let shaded = patch(&[((0.0, 0.0), &|_| 21.0)]);
    let ask = |now: &str| garden(at_greenwich(now), &shaded, t("2026-12-28T12:00:00Z"), None).unwrap().lines;
    let no_sun = Say::NoSunOn { day: t("2026-12-28T00:00:00Z") };
    assert_eq!((&ask("2026-12-28T00:00:00Z")[0], &ask("2026-12-25T09:00:00Z")[0]), (&no_sun, &no_sun));
}

#[test]
fn the_best_seat_is_the_sunniest_point_and_on_a_tie_the_middle() {
    // The first point loses the morning, up to the time the sun is due south.
    let east_side = |bearing: f64| if bearing < 180.0 { 80.0 } else { 0.0 };
    let garden =
        patch(&[((0.0, 0.0), &east_side), ((3.0, 0.0), &open), ((0.0, -2.0), &open), ((0.0, 2.5), &open)]);
    let day = day_at("2026-12-25", &garden);
    let seat = day.best_seat.unwrap();
    assert_eq!((seat.east_m, seat.north_m), (0.0, -2.0));
    assert_windows(&[seat.window], &[between("2026-12-25", "08:07", "15:53")]);
    assert_eq!(i64::from(seat.lit_min) * MINUTE, seat.window.seconds());
    // Three of four points in the morning, all of them after midday.
    assert_eq!((day.lit_pct[10 * 12], day.lit_pct[14 * 12]), (75, 100));
}

#[test]
fn half_a_patch_in_sun_is_not_most_of_it() {
    let half = patch(&[((0.0, 0.0), &open), ((1.0, 0.0), &|_| 63.0)]);
    let day = day_at("2026-12-25", &half);
    assert_eq!((day.lit_pct[144], &day.windows), (50, &vec![]));
    assert!(day.hours.iter().all(|h| h.lit_min == 0) && !day.hours.is_empty());
}

#[test]
fn sunny_hours_are_joined_to_the_chance_of_a_clear_sky() {
    let field = patch(&[((0.0, 0.0), &open)]);
    let hours = hours_from("2026-12-25T06:00:00Z", 6, |h| match h.at.civil().hour {
        9 => h,
        // Three quarters of the way from p25 to p50: 25% + 0.75 x 25%, shown as 45%.
        10 => Hour { cloud: spread(0.1, 0.2, 0.6, 0.8, 1.0), ..h },
        // Solid cloud in nine cases out of ten, and hardly less in the last.
        11 => Hour { cloud: spread(1.0, 1.0, 1.0, 1.0, 1.0), ..h },
        _ => Hour { cloud: spread(0.0, 0.0, 0.0, 0.0, 0.2), ..h },
    });
    let mut near = near(hours);
    let clear = |near: &NearForecast| {
        let day = garden(at_greenwich("2026-12-25T06:00:00Z"), &field, t("2026-12-25T06:00:00Z"), Some(near));
        let percent = |h: &sl_engine::garden::GardenHour| h.clear.map(sl_core::Chance::percent);
        day.unwrap().hours.iter().map(percent).collect::<Vec<_>>()
    };
    // From 8 to 15. Nothing is known about 9, and the forecast ends at 12.
    assert_eq!(clear(&near), [Some(95), None, Some(45), Some(5), None, None, None, None]);
    // One raw model run has no spread, so it cannot give odds.
    near.calibrated = false;
    assert_eq!(clear(&near), [Some(95), None, Some(45), None, None, None, None, None]);
}

#[test]
fn a_scan_with_gaps_makes_no_promises() {
    let mut garden = patch(&[((0.0, 0.0), &open)]);
    garden.coverage = 0.89;
    let day = day_at("2027-06-21", &garden);
    assert_eq!((day.season, day.best_seat), (Season::Unknown, None));
    assert_eq!(day.lines, [Say::ScanHasGaps { coverage_pct: 89 }]);
    garden.covered_by_m = Some(2.5);
    let overhead = Say::Overhead { height_m: 2.5 };
    assert_eq!(
        day_at("2027-06-21", &garden).lines,
        [Say::ScanHasGaps { coverage_pct: 89 }, overhead.clone()]
    );
    garden.coverage = 1.0;
    assert_eq!(day_at("2027-06-21", &garden).lines[0], overhead);
}

#[test]
fn a_patch_that_cannot_be_read_is_refused() {
    type Break = fn(&mut Patch);
    let breaks: [Break; 8] = [
        |p| p.version += 1,
        |p| p.points.clear(),
        |p| p.points = vec![p.points[0].clone(); Patch::MAX_POINTS + 1],
        |p| p.points[0].skyline_cdeg.truncate(719),
        |p| p.points[0].skyline_cdeg[5] = 9_001,
        |p| p.points[0].north_m = f32::NAN,
        |p| p.coverage = f32::NAN,
        |p| p.coverage = 1.1,
    ];
    let now = "2026-12-25T12:00:00Z";
    for (n, spoil) in breaks.iter().enumerate() {
        let mut scan = patch(&[((0.0, 0.0), &open)]);
        spoil(&mut scan);
        assert_eq!(garden(at_greenwich(now), &scan, t(now), None), None, "break {n}");
    }
}

proptest! {
    // A year of sun for each case.
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn any_patch_on_any_day_makes_sense(
        heights in prop::collection::vec((0u16..=9_000, 0u16..=9_000, -50.0f32..50.0, any::<f32>()), 1..=32),
        coverage in 0.0f32..=1.0,
        covered in prop::option::of(any::<f32>()),
        cloud in prop::array::uniform5(any::<f32>()),
        day in 0i64..253_402_000_000,
        lon in -18_000i32..=18_000,
        lat in -9_000i32..=9_000,
    ) {
        let mut scan = patch(&[((0.0, 0.0), &open)]);
        let first = scan.points[0].clone();
        scan.points = heights.iter().map(|(south, north, east_m, north_m)| {
            let mut point = first.clone();
            (point.east_m, point.north_m) = (*east_m, *north_m);
            point.skyline_cdeg = (0..720).map(|i| if (180..540).contains(&i) { *south } else { *north }).collect();
            point
        }).collect();
        (scan.coverage, scan.covered_by_m) = (coverage, covered);
        let day = UnixTime(day);
        let [a, b, c, d, e] = cloud;
        let hour = Hour { cloud: spread(a, b, c, d, e), ..Hour::empty(day.hour_floor()) };
        let key = format!("{:.2},{:.2}", f64::from(lat) / 100.0, f64::from(lon) / 100.0);
        let clock = b_common::Hours(i64::from(lon) / 1_500);
        let scene = sl_engine::Scene { cell: sl_core::Cell::from_key(&key).unwrap(), now: day, clock: &clock };
        let Some(found) = garden(scene, &scan, day, Some(&near(vec![hour]))) else {
            prop_assert!(heights.iter().any(|(.., north_m)| !north_m.is_finite()));
            return Ok(());
        };
        prop_assert_eq!(found.lit_pct.len(), 288);
        prop_assert!(found.windows.windows(2).all(|w| w[0].to < w[1].from));
        prop_assert!(found.windows.iter().all(|w| w.from < w.to));
        prop_assert!(found.hours.iter().all(|h| h.lit_min <= 60));
        let sunny = found.lit_pct.iter().any(|pct| *pct > 0);
        for line in &found.lines {
            match line {
                Say::NoSunOn { .. } | Say::NoDirectSun => prop_assert!(!sunny),
                Say::SunToday { window } | Say::BestSeat { window } => prop_assert!(window.seconds() >= 300),
                Say::SunReturns { earliest, latest } | Say::SunLeaves { earliest, latest } => {
                    prop_assert!(day < *earliest && earliest <= latest);
                    prop_assert!(latest.since(day) <= 366 * DAY);
                }
                _ => {}
            }
        }
    }
}
