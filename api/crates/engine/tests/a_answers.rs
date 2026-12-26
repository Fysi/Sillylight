//! Washing, windscreen and the driest hour.
#![allow(clippy::panic, clippy::unwrap_used, clippy::indexing_slicing, reason = "these are tests")]

mod a_shared;

use a_shared::{Edit, at, calm, change, exactly, hourly, scene, window};
use sl_core::{
    Between, Chance, Input, NearForecast, Patch, Say, Spread, Sunshine, SunshineHour,
    scan::{PatchPoint, StandingOn, Survey},
    time::HOUR,
};
use sl_engine::{
    Label,
    answers::{Answer, AnswerKind, Inputs, answers},
};

/// 7:20 on a June morning in London.
const MORNING: &str = "2026-06-10T06:20:00Z";
/// 9pm on a December evening.
const EVENING: &str = "2026-12-10T21:00:00Z";

fn ask(now: &str, near: &NearForecast, sunshine: Option<&Sunshine>, patch: Option<&Patch>) -> Vec<Answer> {
    answers(scene(now), Inputs { near, sunshine, patch })
}

/// The same sunshine in every hour of three days.
fn sunshine(now: &str, wm2: f32) -> Sunshine {
    let start = at(now).hour_floor();
    let hour = |n| SunshineHour { at: start.plus(n * HOUR), shortwave_wm2: wm2 };
    Sunshine { hours: (0..72).map(hour).collect(), sources: Vec::new() }
}

fn hours(now: &str, from: i64, to: i64) -> Between {
    let start = at(now).hour_floor();
    Between::new(start.plus(from * HOUR), start.plus(to * HOUR))
}

fn pct(percent: u8) -> Chance {
    percent.try_into().unwrap()
}

#[test]
fn one_of_each_kind_in_order_whatever_is_missing() {
    let kinds =
        |near: &NearForecast| ask(MORNING, near, None, None).iter().map(|a| a.kind).collect::<Vec<_>>();
    let all = [AnswerKind::Washing, AnswerKind::Windscreen, AnswerKind::DriestHour];
    let mut near = calm(at(MORNING));
    assert_eq!(kinds(&near), all);
    near.hours.clear();
    assert_eq!(kinds(&near), all);
    for answer in ask(MORNING, &near, None, None) {
        assert_eq!((answer.say, answer.window), (None, None));
        assert!(!answer.missing.is_empty(), "{:?} names nothing", answer.kind);
    }
}

// Washing.

/// 20 °C, 60% humidity and 4 m/s.
fn drying_day(now: &str) -> NearForecast {
    let mut near = calm(at(now));
    change(&mut near, 0..72, |h| {
        (h.temp_c, h.humidity, h.wind_ms) = (exactly(20.0), exactly(0.6), exactly(4.0));
    });
    near
}

fn washing(now: &str, near: &NearForecast, sun: Option<&Sunshine>) -> Answer {
    ask(now, near, sun, None).remove(0)
}

fn dries_in(answer: &Answer) -> (Between, f32) {
    match answer.say {
        Some(Say::WashingOut { hang, dry_in_h } | Say::WashingSlow { hang, dry_in_h }) => (hang, dry_in_h),
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn a_towel_on_a_good_day() {
    // By a separate Python version of the formula: 0.2535 kg/m² an hour with 500 W/m² of sun, for 1.25 × 0.27 kg/m².
    let answer = washing(MORNING, &drying_day(MORNING), Some(&sunshine(MORNING, 500.0)));
    let (hang, dry_in_h) = dries_in(&answer);
    assert!(matches!(answer.say, Some(Say::WashingOut { .. })));
    assert!((dry_in_h - 1.331).abs() < 0.005, "{dry_in_h}");
    // The next full hour, and long enough.
    assert_eq!(hang, hours(MORNING, 1, 3));
    assert_eq!(answer.window, Some(hang));
    assert_eq!((answer.label, answer.missing.as_slice()), (Label::GoodEstimate, [].as_slice()));
    assert!(!answer.used_patch);
}

#[test]
fn a_dull_day_takes_longer_and_a_damp_one_too_long() {
    let mut dull = drying_day(MORNING);
    change(&mut dull, 0..72, |h| (h.temp_c, h.humidity) = (exactly(12.0), exactly(0.65)));
    let (_, dry_in_h) = dries_in(&washing(MORNING, &dull, Some(&sunshine(MORNING, 50.0))));
    assert!((3.0..6.0).contains(&dry_in_h), "{dry_in_h}");
    assert!(matches!(
        washing(MORNING, &dull, Some(&sunshine(MORNING, 50.0))).say,
        Some(Say::WashingSlow { .. })
    ));
    // 0.0382 kg/m² an hour at 8 °C and 85%: nearly nine hours.
    change(&mut dull, 0..72, |h| (h.temp_c, h.humidity) = (exactly(8.0), exactly(0.85)));
    let damp = washing(MORNING, &dull, Some(&sunshine(MORNING, 50.0)));
    assert_eq!((damp.say, damp.window), (Some(Say::WashingIndoors), None));
}

#[test]
fn washing_waits_for_the_rain_to_pass() {
    let sun = sunshine(MORNING, 500.0);
    let mut near = drying_day(MORNING);
    change(&mut near, 1..4, |h| h.rain = hourly(0.6));
    assert_eq!(dries_in(&washing(MORNING, &near, Some(&sun))).0, hours(MORNING, 4, 6));
    // The hours look harmless, but the window that was published for them does not.
    near.windows.push(window(at(MORNING).hour_floor().plus(4 * HOUR), 3, 0.4));
    let after = dries_in(&washing(MORNING, &near, Some(&sun))).0;
    assert_eq!(after, hours(MORNING, 4, 6), "0% and 0% are within the 40%, so the rain is in the third hour");
    near.windows.push(window(at(MORNING).hour_floor().plus(4 * HOUR), 2, 0.4));
    assert_eq!(dries_in(&washing(MORNING, &near, Some(&sun))).0, hours(MORNING, 5, 7));

    // 11% in each of two hours could be 22% over both, which reads as 20%. 12% could be 24%, which reads as 25%.
    near.windows.clear();
    change(&mut near, 0..72, |h| h.rain = hourly(0.11));
    assert_eq!(dries_in(&washing(MORNING, &near, Some(&sun))).0, hours(MORNING, 1, 3));
    change(&mut near, 0..72, |h| h.rain = hourly(0.12));
    assert_eq!(washing(MORNING, &near, Some(&sun)).say, Some(Say::WashingIndoors));
}

#[test]
fn washing_comes_in_before_sunset_and_goes_out_in_the_morning() {
    // The towel needs 80 minutes. The sun sets at 9:15pm, so 8pm is too late.
    let late = "2026-06-10T18:50:00Z";
    let answer = washing(late, &drying_day(late), Some(&sunshine(late, 500.0)));
    assert_eq!(dries_in(&answer).0.from, at("2026-06-11T06:00:00Z"), "7am tomorrow");
    // In December the sun is down by 4pm, so what is hung at noon has under four hours. Tomorrow it rises at 7:55am.
    let noon = "2026-12-10T11:50:00Z";
    let mut near = drying_day(noon);
    change(&mut near, 0..72, |h| (h.temp_c, h.humidity) = (exactly(9.0), exactly(0.75)));
    let (hang, dry_in_h) = dries_in(&washing(noon, &near, Some(&sunshine(noon, 60.0))));
    assert_eq!(hang, Between::new(at("2026-12-11T08:00:00Z"), at("2026-12-11T14:00:00Z")));
    assert!((5.0..6.0).contains(&dry_in_h), "{dry_in_h}");
}

#[test]
fn no_sunshine_figure_counts_as_no_sun() {
    let near = drying_day(MORNING);
    let (sunny, unknown) =
        (washing(MORNING, &near, Some(&sunshine(MORNING, 0.0))), washing(MORNING, &near, None));
    assert_eq!(unknown.say, sunny.say, "never a guess at the sun");
    assert_eq!((unknown.label, unknown.missing), (Label::RuleOfThumb, vec![Input::Radiation]));
    assert_eq!((sunny.label, sunny.missing), (Label::GoodEstimate, vec![]));
    let mut raw = near.clone();
    raw.calibrated = false;
    assert_eq!(washing(MORNING, &raw, Some(&sunshine(MORNING, 0.0))).label, Label::RuleOfThumb);
}

#[test]
fn washing_names_what_it_cannot_do_without() {
    let gone: [(Input, Edit); 4] = [
        (Input::Temperature, |h| h.temp_c = None),
        (Input::Humidity, |h| h.humidity = None),
        (Input::Wind, |h| h.wind_ms = None),
        (Input::Rain, |h| h.rain = None),
    ];
    for (input, remove) in gone {
        let mut near = drying_day(MORNING);
        change(&mut near, 0..72, remove);
        let answer = washing(MORNING, &near, Some(&sunshine(MORNING, 500.0)));
        assert_eq!((answer.say, answer.missing), (None, vec![input]));
    }
}

// Windscreen.

/// A clear and still night at 2 °C with 90% humidity, but only from midnight on.
fn frosty_night() -> NearForecast {
    let mut near = calm(at(EVENING));
    change(&mut near, 3..24, |h| {
        (h.temp_c, h.humidity, h.wind_ms) = (exactly(2.0), exactly(0.9), exactly(1.0));
        (h.cloud, h.low_cloud) = (exactly(0.0), exactly(0.0));
    });
    near
}

fn windscreen(near: &NearForecast, patch: Option<&Patch>) -> Answer {
    ask(EVENING, near, None, patch).remove(1)
}

fn patch(sky_views: &[f32]) -> Patch {
    let point = |sky_view: &f32| PatchPoint {
        east_m: 0.0,
        north_m: 0.0,
        sky_view: *sky_view,
        skyline_cdeg: vec![0; Patch::BEARINGS],
    };
    Patch {
        version: Patch::VERSION,
        made_at: at(EVENING),
        survey: Survey { id: "test".into(), name: "Made up".into(), flown: "2026".into(), cell_m: 0.5 },
        sources: Vec::new(),
        standing_on: StandingOn::Ground,
        covered_by_m: None,
        coverage: 1.0,
        points: sky_views.iter().map(point).collect(),
    }
}

/// The morning that starts at 5am tomorrow.
fn maybe(percent: u8) -> Say {
    Say::WindscreenMaybe { morning: hours(EVENING, 8, 9).from, chance: pct(percent) }
}

fn icy(percent: u8) -> Say {
    Say::WindscreenIcy { morning: hours(EVENING, 8, 9).from, chance: pct(percent) }
}

#[test]
fn a_clear_night_freezes_the_glass() {
    // By a separate Python version of the formula the glass is at -2.195 °C: 94% likely to be below zero.
    let answer = windscreen(&frosty_night(), None);
    assert_eq!(answer.say, Some(icy(95)));
    // 5am to 10am tomorrow.
    assert_eq!(answer.window, Some(hours(EVENING, 8, 13)));
    assert_eq!((answer.label, answer.missing), (Label::RuleOfThumb, vec![]));
}

#[test]
fn a_tree_over_the_car_helps() {
    let near = frosty_night();
    // 0.375 × 0.8 is a sky view of 0.3: the glass is at 0.427 °C, and 38% likely to freeze.
    let sheltered = windscreen(&near, Some(&patch(&[0.25, 0.5])));
    assert_eq!(sheltered.say, Some(maybe(40)));
    assert!(sheltered.used_patch);
    let open = windscreen(&near, Some(&patch(&[1.0, 1.0])));
    assert!(!open.used_patch, "an open patch changes nothing");
    assert_eq!(open, windscreen(&near, None));
    for useless in [patch(&[]), patch(&[f32::NAN])] {
        assert_eq!(windscreen(&near, Some(&useless)), open);
    }
}

#[test]
fn a_high_sun_keeps_the_glass_as_warm_as_the_air() {
    let night = "2026-06-10T02:00:00Z";
    let mut near = calm(at(night));
    // 2 °C at 8am and 9am, when the sun is 27 degrees up or more. The chance that it is really below zero is 8%.
    change(&mut near, 5..7, |h| {
        (h.temp_c, h.humidity, h.wind_ms) = (exactly(2.0), exactly(0.9), exactly(1.0));
        (h.cloud, h.low_cloud) = (exactly(0.0), exactly(0.0));
    });
    let answer = ask(night, &near, None, None).remove(1);
    // 5am in London.
    let morning = at("2026-06-10T04:00:00Z");
    assert_eq!(answer.say, Some(Say::WindscreenMaybe { morning, chance: pct(10) }));
}

#[test]
fn a_night_too_warm_for_ice_is_not_asked_about() {
    let night = |p10: f32| {
        let mut near = calm(at(EVENING));
        change(&mut near, 0..24, |h| h.temp_c = Some(Spread { p10, ..exactly(12.0).unwrap() }));
        near
    };
    assert_eq!(windscreen(&night(8.0), None).say, Some(maybe(5)), "there is no all-clear");
    let mut warm = night(8.1);
    let answer = windscreen(&warm, Some(&patch(&[0.25, 0.5])));
    assert_eq!((answer.say, answer.window, answer.used_patch), (None, None, false));
    assert_eq!(answer.missing, [], "nothing is missing: that would be shown");
    change(&mut warm, 0..24, |h| (h.wind_ms, h.rain) = (None, None));
    assert_eq!(windscreen(&warm, None).missing, [], "nor is what it did not need");

    change(&mut warm, 5..6, |h| h.temp_c = exactly(7.0));
    assert_eq!(windscreen(&warm, None).missing, [Input::Wind], "it is cold enough at 2am");
    let mut unknown = night(12.0);
    change(&mut unknown, 8..9, |h| h.temp_c = None);
    assert_eq!(
        windscreen(&unknown, None).missing,
        [Input::Temperature],
        "nobody knows how warm it is at 5am"
    );
}

#[test]
fn a_cold_car_park_in_april_gets_its_answer() {
    let evening = "2026-04-14T20:00:00Z";
    let mut near = calm(at(evening));
    change(&mut near, 0..24, |h| {
        (h.temp_c, h.humidity, h.wind_ms) = (exactly(5.0), exactly(0.8), exactly(1.0));
        (h.cloud, h.low_cloud) = (exactly(0.0), exactly(0.0));
    });
    // By the same Python version the glass is at 0.77 °C at 5am, and 29% likely to freeze.
    let say = Say::WindscreenMaybe { morning: at("2026-04-15T04:00:00Z"), chance: pct(30) };
    assert_eq!(ask(evening, &near, None, None).remove(1).say, Some(say));
}

#[test]
fn dry_air_leaves_no_frost_unless_rain_wet_the_glass() {
    let mut near = frosty_night();
    // At 3 °C and 50% the glass is at -1.8 °C, but the frost point is -5.7 °C.
    change(&mut near, 3..24, |h| (h.temp_c, h.humidity) = (exactly(3.0), exactly(0.5)));
    assert_eq!(windscreen(&near, None).say, Some(maybe(5)));
    change(&mut near, 7..8, |h| h.rain = hourly(0.6));
    let wet = windscreen(&near, None);
    assert_eq!(wet.say, Some(icy(60)), "it freezes if it rained");
    assert_eq!(wet.missing, []);
    change(&mut near, 7..8, |h| h.rain = hourly(0.0));
    change(&mut near, 4..5, |h| h.rain = hourly(0.6));
    let dried = windscreen(&near, None);
    assert_eq!(dried.say, Some(maybe(5)), "it had four hours to dry");
    change(&mut near, 7..8, |h| h.rain = None);
    let unknown = windscreen(&near, None);
    assert_eq!((unknown.missing.as_slice(), unknown.say.is_some()), ([Input::Rain].as_slice(), true));
    assert!(matches!(unknown.say, Some(Say::WindscreenIcy { .. })), "it may have rained");
}

#[test]
fn a_guess_that_it_rained_before_now_is_named() {
    let early = "2026-12-10T05:20:00Z";
    let ask = |temp_c| {
        let mut near = calm(at(early));
        change(&mut near, 0..6, |h| {
            (h.temp_c, h.humidity, h.wind_ms) = (exactly(temp_c), exactly(0.5), exactly(1.0));
            (h.cloud, h.low_cloud) = (exactly(0.0), exactly(0.0));
        });
        ask(early, &near, None, None).remove(1)
    };
    // Dry air, so only water that is already on the glass can freeze. Nobody said whether there is any.
    let cold = ask(3.0);
    assert!(matches!(cold.say, Some(Say::WindscreenIcy { .. })));
    assert_eq!(cold.missing, [Input::Rain]);
    assert_eq!(ask(8.0).missing, [], "it makes no difference");
}

#[test]
fn a_windscreen_answer_needs_the_whole_balance() {
    let gone: [(Input, Edit); 4] = [
        (Input::Temperature, |h| h.temp_c = None),
        (Input::Humidity, |h| h.humidity = None),
        (Input::Wind, |h| h.wind_ms = None),
        (Input::Cloud, |h| h.cloud = None),
    ];
    for (input, remove) in gone {
        let mut near = frosty_night();
        change(&mut near, 0..72, remove);
        let answer = windscreen(&near, None);
        assert_eq!((answer.say, answer.window, answer.missing), (None, None, vec![input]));
    }
}

// Driest hour.

fn driest(now: &str, chances: &[f32]) -> Answer {
    let mut near = calm(at(now));
    change(&mut near, 0..72, |h| h.rain = hourly(0.9));
    for (n, p) in chances.iter().enumerate() {
        near.hours[n].rain = hourly(*p);
    }
    ask(now, &near, None, None).remove(2)
}

#[test]
fn the_driest_hour_is_the_first_of_the_best() {
    let noon = "2026-10-10T11:20:00Z";
    // This hour has begun. 12% and 9% both read as 10%, so there is no point in waiting for the second.
    let answer = driest(noon, &[0.0, 0.4, 0.12, 0.3, 0.09]);
    let window = hours(noon, 2, 3);
    assert_eq!(answer.say, Some(Say::DriestHour { window, chance: pct(10) }));
    assert_eq!((answer.window, answer.label), (Some(window), Label::GoodEstimate));
    let on_the_hour = driest("2026-10-10T11:00:00Z", &[0.0, 0.4]);
    assert_eq!(on_the_hour.window, Some(hours("2026-10-10T11:00:00Z", 0, 1)));
}

#[test]
fn a_wet_day_has_only_a_least_bad_hour() {
    let noon = "2026-10-10T11:20:00Z";
    let say = |p| driest(noon, &[0.9, 0.9, p]).say;
    let window = hours(noon, 2, 3);
    assert_eq!(say(0.40), Some(Say::DriestHour { window, chance: pct(40) }));
    assert_eq!(say(0.45), Some(Say::NoDryHour { least_bad: window, chance: pct(45) }));
}

#[test]
fn nobody_is_sent_out_at_three_in_the_morning() {
    // Dry at 3am, wet all day.
    let mut chances = [0.9; 40];
    chances[6] = 0.0;
    chances[12] = 0.2;
    let evening = "2026-12-10T21:00:00Z";
    assert_eq!(driest(evening, &chances).window, Some(hours(evening, 12, 13)));
}

#[test]
fn unknown_hours_are_not_dry_hours() {
    let noon = "2026-10-10T11:20:00Z";
    let mut near = calm(at(noon));
    change(&mut near, 0..72, |h| h.rain = hourly(0.3));
    change(&mut near, 2..3, |h| h.rain = None);
    let answer = ask(noon, &near, None, None).remove(2);
    assert_eq!(answer.window, Some(hours(noon, 1, 2)));
    assert_eq!(answer.missing, [Input::Rain]);
}
