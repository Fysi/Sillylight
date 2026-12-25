//! Whatever comes in, something true comes out.
#![allow(clippy::unwrap_used, reason = "these are tests")]

mod a_shared;

use a_shared::{at, calm, scene, warnings};
use proptest::{collection::vec, option::weighted, prelude::*};
use sl_core::{
    Between, Bucket, Cell, Check, DayTally, Hour, Input, Mood, NearForecast, Patch, Probability, RainEvent,
    RainOdds, Receipts, Say, Spread, Sunshine, SunshineHour, UnixTime, WarningStatus, Warnings, WindowOdds,
    scan::{PatchPoint, StandingOn, Survey},
    time::HOUR,
};
use sl_engine::{
    Scene,
    answers::{Inputs, answers},
    forecast::{Brief, brief, second_opinion},
    receipts::marks,
    voice::mood,
};

const NOW: &str = "2026-10-24T11:20:00Z";

/// Ordinary numbers most of the time, and now and then the largest there are. Never NaN.
fn number(ordinary: std::ops::Range<f32>) -> impl Strategy<Value = f32> {
    prop_oneof![
        20 => ordinary,
        1 => prop::sample::select(vec![f32::MIN, f32::MAX, f32::INFINITY, f32::NEG_INFINITY, 0.0, -273.15, -243.12]),
    ]
}

/// Percentiles in any order.
fn spread(ordinary: std::ops::Range<f32>) -> impl Strategy<Value = Option<Spread>> {
    let five = [
        number(ordinary.clone()),
        number(ordinary.clone()),
        number(ordinary.clone()),
        number(ordinary.clone()),
        number(ordinary),
    ];
    weighted(0.95, five.prop_map(|[p10, p25, p50, p75, p90]| Spread { p10, p25, p50, p75, p90 }))
}

/// Chances that need not fall with the amount.
fn odds(period_h: u8) -> impl Strategy<Value = Option<RainOdds>> {
    let point = (prop::sample::select(vec![0.0, 0.1, 0.25, 0.5, 4.0, 10.0, 40.0, 1e30]), 0.0f32..=1.0);
    vec(point, 1..6).prop_map(move |curve| RainOdds::new(period_h, curve))
}

fn probability() -> impl Strategy<Value = Option<Probability>> {
    weighted(0.95, (0.0f64..=1.0).prop_map(|p| Probability::new(p * p * p).unwrap()))
}

/// A time near now, or anywhere at all.
fn time() -> impl Strategy<Value = UnixTime> {
    prop_oneof![
        20 => (-30i64..80).prop_map(|h| at(NOW).hour_floor().plus(h * HOUR)),
        1 => (-200_000i64..200_000).prop_map(|s| at(NOW).plus(s)),
        1 => prop::sample::select(vec![UnixTime(i64::MIN / 4), UnixTime(0), UnixTime(i64::MAX / 4)]),
    ]
}

prop_compose! {
    fn hour()(
        temps in (spread(-10.0..35.0), spread(-15.0..38.0)),
        rain in odds(1),
        chances in (probability(), probability()),
        wind in (spread(0.0..20.0), spread(0.0..30.0)),
        air in (spread(0.0..1.0), spread(0.0..1.0), spread(0.0..1.0), spread(0.0..30_000.0)),
    ) -> Hour {
        let ((temp_c, feels_c), (snow, lightning), (wind_ms, gust_ms)) = (temps, chances, wind);
        let (humidity, cloud, low_cloud, visibility_m) = air;
        Hour {
            temp_c, feels_c, rain, snow, lightning, wind_ms, gust_ms, humidity, cloud, low_cloud, visibility_m,
            ..Hour::empty(UnixTime(0))
        }
    }
}

prop_compose! {
    /// Everything is known, it is too warm for ice and too dry for a flood. Each limit is met about once in a
    /// hundred hours.
    fn complete_hour()(
        gust in 0.0f32..20.2,
        snow in 0.0f64..0.101,
        lightning in 0.0f64..0.0505,
        visibility in 100.0f32..10_000.0,
        feels in (-8.2f32..0.0, 0.0f32..30.3),
        temp in 10.0f32..35.0,
    ) -> Hour {
        let same = |v| Some(Spread { p10: v, p25: v, p50: v, p75: v, p90: v });
        Hour {
            temp_c: same(temp),
            feels_c: Some(Spread { p10: feels.0, p90: feels.1, ..same(0.0).unwrap() }),
            rain: RainOdds::new(1, vec![(0.1, 0.3), (0.25, 0.2), (1.0, 0.05), (12.0, 0.0)]),
            snow: Some(Probability::new(snow).unwrap()),
            lightning: Some(Probability::new(lightning).unwrap()),
            wind_ms: same(3.0),
            gust_ms: Some(Spread { p90: gust, ..same(3.0).unwrap() }),
            humidity: same(0.7),
            cloud: same(0.5),
            low_cloud: same(0.3),
            visibility_m: Some(Spread { p10: visibility, ..same(10_000.0).unwrap() }),
            ..Hour::empty(UnixTime(0))
        }
    }
}

fn window() -> impl Strategy<Value = WindowOdds> {
    let period = prop::sample::select(vec![0u8, 1, 3, 6, 12, 24, 255]);
    let parts =
        period.prop_flat_map(|period_h| (time(), prop_oneof![Just(period_h), 0u8..30], odds(period_h)));
    parts.prop_filter_map("no curve", |(from, length_h, odds)| {
        let window = Between::new(from, from.plus(i64::from(length_h) * HOUR));
        Some(WindowOdds { window, odds: odds?, issued_at: from })
    })
}

/// Mostly hours in a row, with holes. Now and then any times in any order.
fn hours() -> impl Strategy<Value = Vec<Hour>> {
    let in_a_row = (vec((hour(), prop::bool::weighted(0.97)), 0..80), -4i64..4).prop_map(|(hours, first)| {
        let start = at(NOW).hour_floor().plus(first * HOUR);
        let timed =
            (0..).zip(hours).map(|(n, (hour, keep))| (Hour { at: start.plus(n * HOUR), ..hour }, keep));
        timed.filter(|(_, keep)| *keep).map(|(hour, _)| hour).collect()
    });
    let jumbled = vec((hour(), time()), 0..40)
        .prop_map(|hours| hours.into_iter().map(|(hour, at)| Hour { at, ..hour }).collect());
    prop_oneof![4 => in_a_row, 1 => jumbled]
}

prop_compose! {
    fn near()(
        hours in hours(),
        windows in vec(window(), 0..12),
        issued_at in time(),
        oldest_at in time(),
        calibrated: bool,
        missing in vec(prop::sample::select(vec![Input::Uv, Input::Rain, Input::Snow]), 0..3),
    ) -> NearForecast {
        NearForecast { hours, windows, issued_at, oldest_at, calibrated, missing, ..calm(at(NOW)) }
    }
}

prop_compose! {
    fn some_warnings()(
        status in prop::sample::select(vec![
            WarningStatus::NotConfigured, WarningStatus::Clear, WarningStatus::Active, WarningStatus::Stale,
        ]),
        checked_at in prop::option::of(time()),
        active_until in prop::option::of(time()),
        titled in prop::bool::weighted(0.2),
    ) -> Warnings {
        let active = titled.then(|| "Yellow warning of rain".to_owned()).into_iter().collect();
        Warnings { active, active_until, ..warnings(status, checked_at) }
    }
}

/// Every stretch of time in a fact.
fn stretches(say: &Say) -> Vec<Between> {
    match say {
        Say::RainLikely { starts: w, .. }
        | Say::RainPossible { starts: w, .. }
        | Say::Showers { window: w, .. }
        | Say::RainEasing { ends: w }
        | Say::HeavyRain { window: w, .. }
        | Say::Snow { window: w, .. }
        | Say::Thunder { window: w, .. }
        | Say::Fog { window: w, .. }
        | Say::Disagreement { window: w, .. }
        | Say::WashingOut { hang: w, .. }
        | Say::WashingSlow { hang: w, .. }
        | Say::DriestHour { window: w, .. }
        | Say::NoDryHour { least_bad: w, .. } => vec![*w],
        _ => Vec::new(),
    }
}

fn sound(say: &Say) -> Result<(), TestCaseError> {
    for w in stretches(say) {
        prop_assert!(w.seconds() >= HOUR, "{say:?} is shorter than an hour");
    }
    if let Say::StrongWind { gust_ms: n, .. }
    | Say::WashingOut { dry_in_h: n, .. }
    | Say::WashingSlow { dry_in_h: n, .. } = say
    {
        prop_assert!(n.is_finite() && *n >= 0.0, "{say:?}");
    }
    if let Say::Temperatures { low_c, high_c, .. } = say {
        prop_assert!(low_c <= high_c);
    }
    Ok(())
}

fn ask(near: &NearForecast, warnings: &Warnings) -> (Mood, Brief) {
    let mood = mood(scene(NOW), Some(near), warnings, false);
    (mood, brief(scene(NOW), near, warnings, mood, None))
}

proptest! {
    #[test]
    fn any_forecast_gets_a_sentence_that_holds_up(near in near(), warnings in some_warnings()) {
        let now = at(NOW);
        let (mood, brief) = ask(&near, &warnings);
        sound(&brief.headline)?;
        brief.beside.iter().try_for_each(sound)?;
        if mood == Mood::Hazard {
            prop_assert!(!brief.headline.reassures(), "{:?}", brief.headline);
        }
        prop_assert!(brief.valid_until > now, "valid until {}", brief.valid_until.rfc3339());
        prop_assert!(brief.valid_until <= at("2026-10-24T23:00:00Z"), "past local midnight");
        prop_assert!(!brief.beside.contains(&brief.headline), "said twice");
        if let Say::Dry { until } = brief.headline {
            prop_assert!(until > now && brief.chance.unwrap().chance.percent() <= 20);
        }
        for day in &brief.days {
            prop_assert!(day.to > day.from && day.low_c <= day.high_c);
        }
    }

    #[test]
    fn dry_is_never_said_over_an_hour_or_window_that_disagrees(near in near(), warnings in some_warnings()) {
        let (_, brief) = ask(&near, &warnings);
        if let Say::Dry { until } = brief.headline {
            let claimed = Between::new(at(NOW).hour_floor(), until);
            for hour in near.within(claimed) {
                prop_assert!(hour.rain_chance().unwrap().get() < 0.225, "{hour:?}");
            }
            for w in near.windows.iter().filter(|w| w.window.from >= claimed.from && w.window.to <= until) {
                let is_whole = w.window.seconds() == i64::from(w.odds.period_h) * HOUR && w.window.seconds() > 0;
                let on_the_hour = w.window.from == w.window.from.hour_floor();
                if let Some(p) = w.odds.chance_of(RainEvent::over(w.odds.period_h)).filter(|_| is_whole && on_the_hour) {
                    prop_assert!(p.get() < 0.225, "{w:?}");
                }
            }
        }
    }

    #[test]
    fn any_forecast_gets_three_answers(
        near in near(),
        sun in vec((time(), number(0.0..900.0)), 0..60),
        has_sun: bool,
        views in prop::option::of(vec(prop_oneof![Just(f32::NAN), number(0.0..1.0)], 0..6)),
        place in prop::sample::select(vec![("51.48", "0.00"), ("60.80", "-0.80"), ("78.22", "15.65"), ("-89.99", "0.00")]),
    ) {
        let hours = sun.into_iter().map(|(at, shortwave_wm2)| SunshineHour { at, shortwave_wm2 }).collect();
        let sunshine = Sunshine { hours, sources: Vec::new() };
        let patch = views.map(patch);
        let scene = Scene { cell: Cell::parse(place.0, place.1).unwrap(), ..scene(NOW) };
        let all = answers(scene, Inputs { near: &near, sunshine: has_sun.then_some(&sunshine), patch: patch.as_ref() });
        prop_assert_eq!(all.len(), 3);
        for answer in all {
            prop_assert!(answer.say.is_some() || !answer.missing.is_empty(), "{:?} says nothing", answer.kind);
            answer.say.iter().try_for_each(sound)?;
            if let Some(window) = answer.window {
                prop_assert!(window.seconds() >= HOUR && window.to > at(NOW));
            }
        }
    }

    /// With every input there, the mood follows from the limits and nothing else. They are written out again here.
    #[test]
    fn hazard_means_that_a_limit_is_met(hours in vec(complete_hour(), 30..40)) {
        let start = at(NOW).hour_floor();
        let hours: Vec<Hour> = (0..).zip(hours).map(|(n, h)| Hour { at: start.plus(n * HOUR), ..h }).collect();
        let is_bad = |h: &&Hour| {
            h.gust_ms.unwrap().p90 >= 20.0
                || h.snow.unwrap().get() >= 0.10
                || h.lightning.unwrap().get() >= 0.05
                || h.visibility_m.unwrap().p10 < 200.0
                || h.feels_c.unwrap().p90 >= 30.0
                || h.feels_c.unwrap().p10 <= -8.0
        };
        // The hour that has begun, and the last one to start within 24 hours of now.
        let expected = if hours.iter().take(25).any(|h| is_bad(&h)) { Mood::Hazard } else { Mood::Witty };
        let near = NearForecast { hours, ..calm(at(NOW)) };
        let clear = warnings(WarningStatus::Clear, Some(at(NOW)));
        prop_assert_eq!(mood(scene(NOW), Some(&near), &clear, false), expected);
    }

    #[test]
    fn two_forecasts_compare_without_trouble(near in near(), parts in vec((time(), prop::option::of(1u8..=19)), 0..12)) {
        let part = |(from, step): (UnixTime, Option<u8>)| sl_core::OutlookPart {
            window: Between::new(from, from.plus(6 * HOUR)),
            low_c: None,
            high_c: None,
            rain: step.map(|step| (step * 5).try_into().unwrap()),
            wind_ms: None,
            cloud_pct: None,
            systems: 1,
            includes_weathernext: false,
        };
        let outlook = sl_core::Outlook {
            issued_at: at(NOW),
            parts: parts.into_iter().map(part).collect(),
            sunshine: Sunshine::default(),
            includes_weathernext: false,
            missing: Vec::new(),
            sources: Vec::new(),
        };
        second_opinion(scene(NOW), &near, &outlook).iter().try_for_each(sound)?;
    }

    #[test]
    fn any_receipts_can_be_marked(
        here in vec((time(), 0.0f64..=1.0, any::<Option<bool>>(), any::<bool>(), any::<bool>()), 0..40),
        region in vec((0i64..60, any::<bool>(), any::<[(u32, u32); 3]>(), prop_oneof![0.0f64..1e6, Just(f64::MAX), Just(f64::NAN)]), 0..80),
    ) {
        let check = |(from, said, happened, pending, replayed): (UnixTime, f64, _, _, _)| Check {
            date: at(NOW).date(),
            window: Between::new(from, from.plus(12 * HOUR)),
            issued_at: from,
            event: RainEvent::over(12),
            said: Probability::new(said).unwrap(),
            happened,
            pending,
            truth: None,
            replayed,
        };
        let tally = |(day, replayed, counts, squared_error): (i64, bool, [(u32, u32); 3], f64)| {
            let mut buckets = [Bucket::default(); 10];
            for (bucket, (said, happened)) in buckets.iter_mut().zip(counts) {
                *bucket = Bucket { said, happened, sum: squared_error };
            }
            DayTally { date: at(NOW).plus(day * 24 * HOUR).date(), replayed, event: RainEvent::HOURLY, buckets, squared_error, undecided: 0 }
        };
        let receipts = Receipts {
            here: here.into_iter().map(check).collect(),
            region: region.into_iter().map(tally).collect(),
            sources: Vec::new(),
        };
        let marks = marks(scene(NOW), &receipts);
        prop_assert!(marks.region.len() <= 2);
        for part in &marks.region {
            prop_assert!(part.skill.is_none_or(|skill| part.days >= 30 && skill <= 1.0));
            prop_assert!(part.bins.iter().all(|bin| bin.of > 0 && (0.0..=1.0).contains(&bin.said)));
        }
    }
}

fn patch(views: Vec<f32>) -> Patch {
    let point = |sky_view| PatchPoint { east_m: 0.0, north_m: 0.0, sky_view, skyline_cdeg: Vec::new() };
    Patch {
        version: Patch::VERSION,
        made_at: at(NOW),
        survey: Survey { id: "test".into(), name: "Made up".into(), flown: "2026".into(), cell_m: 0.5 },
        sources: Vec::new(),
        standing_on: StandingOn::Ground,
        covered_by_m: None,
        coverage: 1.0,
        points: views.into_iter().map(point).collect(),
    }
}
