//! The sun, the live sky, and rainbows, sunsets and frost.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "helpers outside #[test] functions, which clippy.toml does not exempt"
)]

mod b_common;

use b_common::{Hours, Uk, at_greenwich, hours_from, near, spread, t};
use proptest::prelude::*;
use sl_core::{
    Between, Cell, Hour, LocalClock, NearForecast, NearbyRain, RadarLook, RainOdds, Say, UnixTime,
    time::{HOUR, MINUTE},
};
use sl_engine::{
    Label, Scene,
    sky::{Sky, SkyMoment, SkyMomentKind, Sun, sky},
};
use sl_testkit::testland_source;

fn sun_at(cell: &str, clock: &dyn LocalClock, now: UnixTime) -> Sun {
    sky(Scene { cell: Cell::from_key(cell).unwrap(), now, clock }, None, None, None).sun
}

fn assert_within(found: Option<UnixTime>, expected: &str, secs: i64) {
    let found = found.unwrap_or_else(|| panic!("nothing found for {expected}"));
    assert!(found.since(t(expected)).abs() <= secs, "{} is not {expected}", found.rfc3339());
}

/// Golden, Colorado, at UTC-7. Two days from the tables of the US Naval Observatory, to the minute, and two from the
/// online calculator of the National Renewable Energy Laboratory, to the second. Both as quoted in pvlib's
/// `test_solarposition.py`.
#[test]
fn sunrise_and_sunset_match_published_times() {
    for (noon, rises, sets) in [
        ("2015-01-01T19:00:00Z", "2015-01-01T14:22:00Z", "2015-01-01T23:47:00Z"),
        ("2015-01-03T19:00:00Z", "2015-01-03T14:22:00Z", "2015-01-03T23:49:00Z"),
        ("2015-01-02T19:00:00Z", "2015-01-02T14:21:55Z", "2015-01-02T23:47:43Z"),
        ("2015-08-02T19:00:00Z", "2015-08-02T12:00:27Z", "2015-08-03T02:13:58Z"),
    ] {
        let sun = sun_at("39.74,-105.18", &Hours(-7), t(noon));
        assert_within(sun.rises, rises, MINUTE);
        assert_within(sun.sets, sets, MINUTE);
    }
}

/// The Royal Observatory, on both solstices and both days that the clocks change. From JPL's DE421 ephemeris
/// through Skyfield 1.55, for the sun's upper edge and 34' of refraction.
#[test]
fn sunrise_and_sunset_at_greenwich_match_an_ephemeris() {
    for (date, rises, sets) in [
        ("2026-12-21", "08:03:06", "15:53:02"),
        ("2027-03-28", "05:45:13", "18:26:04"),
        ("2027-06-21", "03:42:43", "20:20:50"),
        ("2027-10-31", "06:51:10", "16:35:21"),
    ] {
        // Any time of the local day, from just after midnight to just before the next.
        let midnight = Uk.midnight(t(&format!("{date}T12:00:00Z")));
        for now in [midnight, midnight.plus(12 * HOUR), midnight.plus(23 * HOUR - 1)] {
            let sun = sun_at("51.48,0.00", &Uk, now);
            assert_within(sun.rises, &format!("{date}T{rises}Z"), MINUTE);
            assert_within(sun.sets, &format!("{date}T{sets}Z"), MINUTE);
        }
    }
}

#[test]
fn the_sun_stands_where_an_ephemeris_puts_it() {
    // Skyfield and DE421 again.
    for (now, bearing, altitude) in [
        ("2026-12-25T14:00:00Z", 207.82, 10.72),
        ("2026-12-25T20:00:00Z", 277.97, -36.57),
        ("2027-06-21T12:00:00Z", 179.14, 61.96),
    ] {
        let sun = sun_at("51.48,0.00", &Uk, t(now));
        assert!((sun.bearing_deg - bearing).abs() < 0.05, "{now}: {sun:?}");
        assert!((sun.altitude_deg - altitude).abs() < 0.05, "{now}: {sun:?}");
    }
}

#[test]
fn far_north_the_sun_can_stay_up_or_down() {
    // Longyearbyen, Svalbard.
    for (now, up) in [("2027-06-21T12:00:00Z", true), ("2026-12-25T12:00:00Z", false)] {
        let sun = sun_at("78.22,15.65", &Hours(1), t(now));
        assert_eq!((sun.rises, sun.sets, sun.altitude_deg > 0.0), (None, None, up), "{now}");
    }
}

fn plain(hours: Vec<Hour>) -> Sky {
    sky(at_greenwich("2026-12-25T14:20:00Z"), Some(&near(hours)), None, None)
}

fn rain(curve: &[(f32, f32)]) -> Option<RainOdds> {
    RainOdds::new(1, curve.to_vec())
}

#[test]
fn what_is_not_known_is_not_drawn() {
    let nothing = sky(at_greenwich("2026-12-25T14:20:00Z"), None, None, None).live;
    assert_eq!(nothing, sl_engine::sky::Live::default());
    // The forecast is about other hours.
    let known = |h| Hour { cloud: spread(0.5, 0.5, 0.5, 0.5, 0.5), rain: rain(&[(0.1, 0.0)]), ..h };
    assert_eq!(plain(hours_from("2026-12-25T15:00:00Z", 5, known)).live, nothing);
    assert_eq!(plain(hours_from("2026-12-25T14:00:00Z", 1, |h| h)).live, nothing);
}

#[test]
fn the_live_sky_has_the_middle_values_of_this_hour() {
    let live = plain(hours_from("2026-12-25T13:00:00Z", 3, |h| {
        let n = h.at.since(t("2026-12-25T13:00:00Z")) as f32 / 3600.0;
        Hour {
            cloud: spread(0.0, 0.1, 0.3 * n, 0.9, 1.0),
            wind_ms: spread(1.0, 2.0, 5.0 * n, 20.0, 30.0),
            wind_from_deg: Some(90.0 * n),
            visibility_m: spread(1e2, 1e3, 1e4 * n, 5e4, 6e4),
            ..h
        }
    }))
    .live;
    assert_eq!((live.cloud, live.wind_ms, live.wind_from_deg), (Some(0.3), Some(5.0), Some(90.0)));
    assert_eq!((live.visibility_m, live.snow_chance), (Some(1e4), None));
}

#[test]
fn live_rain_is_the_amount_as_likely_to_pass_as_not() {
    let live = |curve: &[(f32, f32)]| {
        plain(hours_from("2026-12-25T14:00:00Z", 1, |h| Hour { rain: rain(curve), ..h })).live.rain_mm_h
    };
    // A quarter of the way from 60% down to 20%, so a quarter of the way from 0.2 to 1 mm.
    let wet = live(&[(0.1, 0.7), (0.2, 0.6), (1.0, 0.2)]).unwrap();
    assert!((wet - 0.4).abs() < 1e-6, "{wet}");
    assert_eq!(live(&[(0.1, 0.4), (0.2, 0.3)]), Some(0.0));
    // 40% for 1 mm says nothing about 0.2 mm.
    assert_eq!(live(&[(1.0, 0.4)]), None);
}

/// Greenwich, Christmas Day at 14:00. The sun is at 208 degrees and 10.7 high, so a bow would stand at 28, and
/// 31.3 high.
const SHOWERY: &str = "2026-12-25T14:00:00Z";

fn drops(bearing_deg: f32) -> NearbyRain {
    NearbyRain { distance_km: 3.0, bearing_deg, mm_h: 2.0 }
}

fn frame(at: UnixTime, nearby: &[NearbyRain]) -> RadarLook {
    RadarLook { at, here_mm_h: Some(0.0), nearby: nearby.to_vec(), sources: vec![testland_source()] }
}

fn half_cloudy(from: &str) -> NearForecast {
    near(hours_from(from, 3, |h| Hour { cloud: spread(0.3, 0.4, 0.5, 0.6, 0.7), ..h }))
}

fn rainbow_at(now: &str, near: Option<&NearForecast>, radar: &RadarLook) -> Option<SkyMoment> {
    let sky = sky(at_greenwich(now), near, Some(radar), None);
    sky.moments.into_iter().find(|m| m.kind == SkyMomentKind::Rainbow)
}

fn rainbow(near: Option<&NearForecast>, radar: &RadarLook) -> Option<Say> {
    rainbow_at(SHOWERY, near, radar).map(|m| m.say)
}

#[test]
fn a_rainbow_stands_opposite_the_sun() {
    let at = t(SHOWERY).plus(-5 * MINUTE);
    let found = rainbow_at(SHOWERY, Some(&half_cloudy(SHOWERY)), &frame(at, &[drops(28.0)])).unwrap();
    let Say::RainbowNow { bearing_deg, top_deg, radar_at } = found.say else { panic!("{found:?}") };
    assert!((bearing_deg - 27.8).abs() < 0.1 && (top_deg - 31.3).abs() < 0.1, "{found:?}");
    assert_eq!((radar_at, found.label), (at, Label::Experimental));
    assert_eq!(found.window, Some(Between::new(t(SHOWERY), at.plus(22 * MINUTE))));
}

#[test]
fn a_rainbow_needs_rain_where_the_bow_would_be() {
    let near = half_cloudy(SHOWERY);
    let with = |rain: &[NearbyRain]| rainbow(Some(&near), &frame(t(SHOWERY), rain));
    let is_now = |say: &Option<Say>| matches!(say, Some(Say::RainbowNow { .. }));
    // 20 degrees to either side, across north.
    assert!(is_now(&with(&[drops(47.0)])) && is_now(&with(&[drops(8.5)])));
    assert_eq!(with(&[drops(49.0)]), Some(Say::RainbowUnlikely));
    assert_eq!(with(&[drops(6.5)]), Some(Say::RainbowUnlikely));
    // Nothing worth a word without a shower about.
    assert_eq!(with(&[]), None);
    assert_eq!(with(&[NearbyRain { distance_km: 10.1, ..drops(28.0) }]), None);
    assert_eq!(with(&[NearbyRain { mm_h: 0.19, ..drops(28.0) }]), None);
    // Rain on the sun's side hides the sun.
    assert_eq!(with(&[drops(28.0), drops(200.0)]), Some(Say::RainbowUnlikely));
}

#[test]
fn a_bow_in_the_north_has_rain_on_both_sides_of_zero() {
    // At noon the sun is due south.
    let noon = "2026-12-25T12:00:00Z";
    let with =
        |bearing| rainbow_at(noon, Some(&half_cloudy(noon)), &frame(t(noon), &[drops(bearing)])).unwrap().say;
    assert!(matches!((with(350.0), with(10.0)), (Say::RainbowNow { .. }, Say::RainbowNow { .. })));
    assert_eq!((with(338.0), with(22.0)), (Say::RainbowUnlikely, Say::RainbowUnlikely));
}

#[test]
fn a_rainbow_needs_the_sun() {
    let radar = frame(t(SHOWERY), &[drops(28.0)]);
    let cloudy =
        |share| near(hours_from(SHOWERY, 1, |h| Hour { cloud: spread(0.0, 0.1, share, 1.0, 1.0), ..h }));
    assert!(matches!(rainbow(Some(&cloudy(0.75)), &radar), Some(Say::RainbowNow { .. })));
    assert_eq!(rainbow(Some(&cloudy(0.8)), &radar), Some(Say::RainbowUnlikely));
    // Nobody knows whether it is out.
    assert_eq!(rainbow(None, &radar), None);
    assert_eq!(rainbow(Some(&near(hours_from(SHOWERY, 1, |h| h))), &radar), None);
}

#[test]
fn a_rainbow_needs_the_sun_low() {
    // 41.0 degrees up at 104, 45.4 up at 111, and long gone.
    let shower_opposite = |now: &str, bearing| {
        let radar = frame(t(now), &[drops(bearing)]);
        rainbow_at(now, Some(&half_cloudy(&now.replace(":30:", ":00:"))), &radar)
    };
    assert!(shower_opposite("2027-06-21T08:30:00Z", 284.0).is_some());
    assert_eq!(shower_opposite("2027-06-21T09:00:00Z", 291.0), None);
    assert_eq!(shower_opposite("2026-12-25T20:00:00Z", 98.0), None);
}

#[test]
fn an_old_radar_frame_is_not_used() {
    let near = half_cloudy(SHOWERY);
    let aged = |secs: i64| {
        let mut radar = frame(t(SHOWERY).plus(-secs), &[drops(28.0)]);
        radar.here_mm_h = Some(1.5);
        let sky = sky(at_greenwich(SHOWERY), Some(&near), Some(&radar), None);
        (sky.live.rain_mm_h, sky.moments.iter().any(|m| m.kind == SkyMomentKind::Rainbow))
    };
    assert_eq!(aged(22 * MINUTE - 1), (Some(1.5), true));
    assert_eq!(aged(22 * MINUTE), (None, false));
    assert_eq!(aged(-1), (None, false), "from the future");
}

#[test]
fn where_the_radar_does_not_reach_the_forecast_says_how_much_rain() {
    let near = near(hours_from(SHOWERY, 1, |h| Hour { rain: rain(&[(0.1, 0.4)]), ..h }));
    let radar = RadarLook { here_mm_h: None, ..frame(t(SHOWERY), &[]) };
    assert_eq!(sky(at_greenwich(SHOWERY), Some(&near), Some(&radar), None).live.rain_mm_h, Some(0.0));
}

/// Christmas Day at Greenwich, when the sun sets at 15:55, seen at 13:00.
fn sunset(fill: impl Fn(Hour) -> Hour) -> Option<SkyMoment> {
    let near = near(hours_from("2026-12-25T13:00:00Z", 6, fill));
    let sky = sky(at_greenwich("2026-12-25T13:00:00Z"), Some(&near), None, None);
    sky.moments.into_iter().find(|m| m.kind == SkyMomentKind::Sunset)
}

fn evening(cloud: f32, low: f32, visibility_m: f32) -> impl Fn(Hour) -> Hour {
    let all = |v| spread(v, v, v, v, v);
    move |h| Hour { cloud: all(cloud), low_cloud: all(low), visibility_m: all(visibility_m), ..h }
}

#[test]
fn a_sunset_needs_something_to_colour_and_a_clear_way_there() {
    let at = t("2026-12-25T15:55:00Z");
    let says = |cloud, low, visibility| sunset(evening(cloud, low, visibility)).unwrap().say;
    assert_eq!(says(0.5, 0.1, 30_000.0), Say::SunsetGood { at });
    assert_eq!(says(0.0, 0.0, 30_000.0), Say::SunsetFair { at }, "a clear sky has nothing to colour");
    assert_eq!(says(0.4, 0.4, 30_000.0), Say::SunsetFair { at }, "all the cloud is low, with gaps");
    assert_eq!(says(1.0, 1.0, 30_000.0), Say::SunsetGrey { at });
    assert_eq!(says(0.5, 0.1, 900.0), Say::SunsetGrey { at }, "fog");
    let moment = sunset(evening(0.5, 0.1, 30_000.0)).unwrap();
    assert_eq!(moment.label, Label::Experimental);
    assert_eq!(moment.window, Some(Between::new(at.plus(-15 * MINUTE), at.plus(25 * MINUTE))));
}

#[test]
fn a_sunset_is_judged_by_the_hour_nearest_to_it_or_not_at_all() {
    let good = evening(0.5, 0.1, 30_000.0);
    let only_at = |hour| sunset(|h| if h.at.civil().hour == hour { good(h) } else { h });
    assert!(only_at(16).is_some());
    assert_eq!(only_at(15), None);
    assert_eq!(sunset(|h| Hour { low_cloud: None, ..good(h) }), None);
    assert_eq!(sunset(|h| Hour { visibility_m: None, ..good(h) }), None);

    // Gone once the colours are.
    let near = near(hours_from("2026-12-25T13:00:00Z", 6, &good));
    let left = |now: &str| sky(at_greenwich(now), Some(&near), None, None).moments.len();
    assert_eq!((left("2026-12-25T16:19:59Z"), left("2026-12-25T16:20:00Z")), (1, 0));
}

/// Hours from noon on Christmas Day, `(hour of the day, chance of frost)`, all others mild.
fn frost(nights: &[(i64, f32)], seen: Option<bool>) -> Option<SkyMoment> {
    let noon = t("2026-12-25T12:00:00Z");
    let near = near(hours_from("2026-12-25T12:00:00Z", 48, |h| {
        let chance = nights.iter().find(|(hour, _)| noon.plus((hour - 12) * HOUR) == h.at).map(|(_, p)| *p);
        // Between p25 = -1 and p50 = m, freezing point is at 25% + 25% / (1 + m).
        let temp_c = match chance {
            Some(p) => {
                let median = 0.25 / (p - 0.25) - 1.0;
                spread(-2.0, -1.0, median, median + 1.0, median + 2.0)
            }
            None => spread(4.0, 5.0, 6.0, 7.0, 8.0),
        };
        Hour { temp_c, ..h }
    }));
    let sky = sky(at_greenwich("2026-12-25T12:30:00Z"), Some(&near), None, seen);
    sky.moments.into_iter().find(|m| m.kind == SkyMomentKind::FirstFrost)
}

#[test]
fn a_first_frost_is_only_news_to_a_garden_that_had_none() {
    // 23:00 to 06:00, then the night after, which is colder.
    let nights = [(23, 0.4), (26, 0.45), (29, 0.4), (30, 0.29), (48, 0.5)];
    assert_eq!(frost(&nights, None), None, "nobody knows whether there was one");
    assert_eq!(frost(&nights, Some(true)), None);
    let found = frost(&nights, Some(false)).unwrap();
    let Say::FirstFrost { night, chance } = found.say else { panic!("{found:?}") };
    // Of the likeliest hour. As independent hours, those three would make 80%.
    assert_eq!((night, chance.percent()), (t("2026-12-25T23:00:00Z"), 45));
    assert_eq!(found.window, Some(Between::new(night, t("2026-12-26T06:00:00Z"))));
    assert_eq!(found.label, Label::GoodEstimate);
}

#[test]
fn a_small_chance_of_frost_is_not_worth_a_line() {
    assert!(frost(&[(27, 0.31)], Some(false)).is_some());
    assert_eq!(frost(&[(27, 0.29)], Some(false)), None);
}

#[test]
fn temperatures_that_make_no_sense_give_no_frost() {
    let with = |temp_c| {
        let near = near(hours_from("2026-12-25T12:00:00Z", 1, |h| Hour { temp_c, ..h }));
        sky(at_greenwich("2026-12-25T12:30:00Z"), Some(&near), None, Some(false)).moments.len()
    };
    assert_eq!(with(spread(-3.0, -2.0, -1.0, 0.0, 1.0)), 1);
    assert_eq!(with(spread(-3.0, -2.0, -1.0, 0.0, -5.0)), 0, "out of order");
    assert_eq!(with(spread(-273.0, -2.0, -1.0, 0.0, 1.0)), 0, "colder than anywhere");
    assert_eq!(with(spread(-3.0, -2.0, f32::NAN, 0.0, 1.0)), 0);
}

prop_compose! {
    fn any_hour(at: UnixTime)(
        v in prop::array::uniform20(prop_oneof![any::<f32>(), -5.0f32..5.0, 0.0f32..=1.0]),
        known in any::<[bool; 6]>(),
        curve in prop::collection::vec((0.0f32..50.0, 0.0f32..=1.0), 1..6),
        period_h in any::<u8>(),
    ) -> Hour {
        let five = |n: usize, known: bool| known.then(|| {
            let mut five = [v[n], v[n + 1], v[n + 2], v[n + 3], v[n + 4]];
            five.sort_by(f32::total_cmp);
            let [a, b, c, d, e] = five;
            spread(a, b, c, d, e)
        }).flatten();
        Hour {
            cloud: five(0, known[0]),
            low_cloud: five(5, known[1]),
            visibility_m: five(10, known[2]),
            temp_c: five(15, known[3]),
            wind_ms: five(3, known[4]),
            wind_from_deg: known[5].then_some(v[0]),
            rain: RainOdds::new(period_h % 3, curve),
            ..Hour::empty(at)
        }
    }
}

proptest! {
    #[test]
    fn any_sky_makes_sense(
        now in 0i64..253_402_000_000,
        (lat, lon) in (-9_000i32..=9_000, -18_000i32..=18_000),
        hours in prop::collection::vec(any_hour(UnixTime(0)), 0..12),
        wet in prop::collection::vec((any::<f32>(), any::<f32>(), any::<f32>()), 0..4),
        near_wet in prop::collection::vec((0.0f32..12.0, 0.0f32..360.0, 0.0f32..5.0), 0..4),
        here in prop::option::of(any::<f32>()),
        age in prop_oneof![Just(None), (-2_000i64..2_000).prop_map(Some), any::<i64>().prop_map(Some)],
        calibrated in any::<bool>(),
        frost_seen in any::<Option<bool>>(),
    ) {
        let now = UnixTime(now);
        let from = now.hour_floor();
        let hours = hours.into_iter().enumerate().map(|(n, h)| Hour { at: from.plus(n as i64 * HOUR), ..h });
        let near = NearForecast { calibrated, ..near(hours.collect()) };
        let nearby: Vec<NearbyRain> = wet.iter().chain(&near_wet)
            .map(|(distance_km, bearing_deg, mm_h)| NearbyRain {
                distance_km: *distance_km, bearing_deg: *bearing_deg, mm_h: *mm_h,
            })
            .collect();
        let radar = age.map(|age| RadarLook { here_mm_h: here, ..frame(now.plus(age), &nearby) });
        let key = format!("{:.2},{:.2}", f64::from(lat) / 100.0, f64::from(lon) / 100.0);
        // Local time near enough to the sun's.
        let clock = Hours(i64::from(lon) / 1_500);
        let scene = Scene { cell: Cell::from_key(&key).unwrap(), now, clock: &clock };
        let found = sky(scene, Some(&near), radar.as_ref(), frost_seen);

        let share = |v: Option<f32>| v.is_none_or(|v| (0.0..=1.0).contains(&v));
        let amount = |v: Option<f32>| v.is_none_or(|v| v.is_finite() && v >= 0.0);
        prop_assert!(share(found.live.cloud) && share(found.live.snow_chance));
        prop_assert!(amount(found.live.rain_mm_h) && amount(found.live.wind_ms));
        prop_assert!(amount(found.live.visibility_m));
        prop_assert!((-90.0..=90.5).contains(&found.sun.altitude_deg));
        if lat.abs() < 6_000 {
            let (rises, sets) = (found.sun.rises.unwrap(), found.sun.sets.unwrap());
            prop_assert!(rises < sets && sets.since(rises) < 19 * HOUR);
            prop_assert_eq!(clock.local_day(rises), clock.local_day(now));
        }
        for m in &found.moments {
            prop_assert!(m.window.is_none_or(|w| w.from < w.to && now < w.to));
            match m.kind {
                SkyMomentKind::FirstFrost => prop_assert_eq!(frost_seen, Some(false)),
                SkyMomentKind::Rainbow => {
                    let age = now.since(radar.as_ref().unwrap().at);
                    prop_assert!((0..22 * MINUTE).contains(&age));
                    prop_assert!((0.0..42.0).contains(&found.sun.altitude_deg));
                }
                SkyMomentKind::Sunset => {}
            }
        }
    }
}
