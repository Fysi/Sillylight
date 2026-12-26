//! Two forecasts side by side.
#![allow(clippy::panic, clippy::unwrap_used, reason = "these are tests")]

mod a_shared;

use a_shared::{at, calm, scene, window};
use sl_core::{Between, NearForecast, Outlook, OutlookPart, RainOdds, Say, Sunshine, WindowOdds, time::HOUR};
use sl_engine::forecast::second_opinion;

const NOW: &str = "2026-10-10T11:20:00Z";

/// Six-hour parts from 12:00 UTC with these chances of 0.5 mm. The outlook is made up.
fn outlook(chances: &[Option<u8>]) -> Outlook {
    let part = |(n, pct): (i64, &Option<u8>)| {
        let from = at("2026-10-10T12:00:00Z").plus(n * 6 * HOUR);
        OutlookPart {
            window: Between::new(from, from.plus(6 * HOUR)),
            low_c: None,
            high_c: None,
            rain: pct.map(|pct| pct.try_into().unwrap()),
            wind_ms: None,
            cloud_pct: None,
            systems: 3,
            includes_weathernext: false,
        }
    };
    Outlook {
        issued_at: at(NOW).plus(-9 * HOUR),
        parts: (0..).zip(chances).map(part).collect(),
        sunshine: Sunshine::default(),
        includes_weathernext: false,
        missing: Vec::new(),
        sources: Vec::new(),
    }
}

/// The region's own odds of 0.5 mm for the same parts. For 0.2 mm they are far higher, to catch a mix-up.
fn near(chances: &[f32]) -> NearForecast {
    let mut near = calm(at(NOW));
    near.windows = (0..)
        .zip(chances)
        .map(|(n, p)| {
            let from = at("2026-10-10T12:00:00Z").plus(n * 6 * HOUR);
            let odds = RainOdds::new(6, vec![(0.1, 1.0), (0.25, 1.0), (0.5, *p), (40.0, 0.0)]).unwrap();
            WindowOdds { window: Between::new(from, from.plus(6 * HOUR)), odds, issued_at: from }
        })
        .collect();
    near
}

fn said(near: &NearForecast, outlook: &Outlook) -> Option<(u8, u8, i64)> {
    match second_opinion(scene(NOW), near, outlook) {
        Some(Say::Disagreement { forecast, outlook, window }) => {
            let part = window.from.since(at("2026-10-10T12:00:00Z")) / (6 * HOUR);
            assert_eq!(window.seconds(), 6 * HOUR);
            Some((forecast.percent(), outlook.percent(), part))
        }
        Some(other) => panic!("{other:?}"),
        None => None,
    }
}

#[test]
fn speaks_up_when_they_are_30_points_apart() {
    assert_eq!(said(&near(&[0.40]), &outlook(&[Some(70)])), Some((40, 70, 0)));
    assert_eq!(said(&near(&[0.70]), &outlook(&[Some(40)])), Some((70, 40, 0)));
    assert_eq!(said(&near(&[0.45]), &outlook(&[Some(70)])), None, "25 points can be noise");
}

#[test]
fn picks_the_biggest_difference() {
    let (near, outlook) = (near(&[0.10, 0.10, 0.90]), outlook(&[Some(50), Some(80), Some(40)]));
    assert_eq!(said(&near, &outlook), Some((10, 80, 1)));
}

#[test]
fn compares_only_the_same_rain_in_the_same_hours() {
    let outlook = outlook(&[Some(90)]);
    let mut shifted = near(&[0.10]);
    for w in &mut shifted.windows {
        w.window = Between::new(w.window.from.plus(HOUR), w.window.to.plus(HOUR));
    }
    assert_eq!(said(&shifted, &outlook), None, "an hour later is not the same window");

    let mut no_half_mm = near(&[]);
    no_half_mm.windows = vec![WindowOdds {
        odds: RainOdds::new(6, vec![(0.1, 0.1), (0.25, 0.1)]).unwrap(),
        ..window(at("2026-10-10T12:00:00Z"), 6, 0.1)
    }];
    assert_eq!(said(&no_half_mm, &outlook), None, "0.25 mm is another event");
    assert_eq!(said(&near(&[]), &outlook), None);
    assert_eq!(said(&near(&[0.10]), &self::outlook(&[None])), None);
}

#[test]
fn is_silent_about_the_past_and_when_either_is_old() {
    let (fresh, other) = (near(&[0.10]), outlook(&[Some(90)]));
    assert!(said(&fresh, &other).is_some());

    let begun = second_opinion(scene("2026-10-10T12:01:00Z"), &fresh, &other);
    assert_eq!(begun, None, "part of it has been and gone");

    let mut old = fresh.clone();
    old.issued_at = at(NOW).plus(-6 * HOUR - 1);
    assert_eq!(said(&old, &other), None);
    old.issued_at = at(NOW).plus(-6 * HOUR);
    assert!(said(&old, &other).is_some());

    let aged = |secs: i64| Outlook { issued_at: at(NOW).plus(-secs), ..other.clone() };
    // As old as the open runs beside WeatherNext 3 get on an ordinary day.
    assert!(said(&fresh, &aged(28 * HOUR)).is_some());
    assert!(said(&fresh, &aged(30 * HOUR)).is_some());
    assert_eq!(said(&fresh, &aged(30 * HOUR + 1)), None);
}
