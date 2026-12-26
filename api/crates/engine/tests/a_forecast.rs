//! The one sentence at the top, and what stands beside it.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "these are tests")]

mod a_shared;

use a_shared::{Edit, at, calm, chance, change, exactly, hourly, no_warnings, scene, warnings, window};
use sl_core::{
    Between, ChanceOf, Input, Mood, NearForecast, RainOdds, Say, Spread, WarningStatus, Warnings, time::HOUR,
};
use sl_engine::{
    forecast::{Brief, HeadlineChance, brief},
    voice::mood,
};

/// A Saturday in October. London is an hour ahead of UTC.
const NOON: &str = "2026-10-10T11:00:00Z";

fn brief_at(now: &str, near: &NearForecast, warnings: &Warnings) -> Brief {
    let scene = scene(now);
    let mood = mood(scene, Some(near), warnings, false);
    brief(scene, near, warnings, mood, None)
}

fn brief_with(now: &str, spoil: impl Fn(&mut NearForecast)) -> Brief {
    let mut near = calm(at(now));
    spoil(&mut near);
    brief_at(now, &near, &no_warnings(at(now)))
}

/// Gives the first hours these chances of rain, and the others none.
fn odds(near: &mut NearForecast, chances: &[f32]) {
    for (n, p) in chances.iter().enumerate() {
        near.hours[n].rain = hourly(*p);
    }
}

/// Hours after the start of the hour that `now` is in.
fn hours(now: &str, from: i64, to: i64) -> Between {
    let start = at(now).hour_floor();
    Between::new(start.plus(from * HOUR), start.plus(to * HOUR))
}

fn pct(percent: u8) -> sl_core::Chance {
    percent.try_into().unwrap()
}

// Dry.

#[test]
fn a_dry_day_says_so_for_18_waking_hours() {
    let brief = brief_with(NOON, |_| {});
    // Noon to 11pm is 11 hours, and 7am to 2pm tomorrow are the other 7.
    assert_eq!(brief.headline, Say::Dry { until: at("2026-10-11T13:00:00Z") });
    assert_eq!(brief.chance.map(|c| c.chance), Some(pct(5)));
}

#[test]
fn a_published_window_beats_the_hours_in_it() {
    let drizzle = |near: &mut NearForecast| {
        odds(near, &[0.03; 12]);
        near.windows.push(window(at(NOON), 6, 0.10));
        near.windows.push(window(at(NOON).plus(6 * HOUR), 6, 0.35));
    };
    let brief = brief_with(NOON, drizzle);
    // 10% for six hours and 3% for each of the next four is 22%, which reads as 20%. The second window ends at
    // midnight, when people are asleep, so it does not lead.
    assert_eq!(brief.headline, Say::Dry { until: at(NOON).plus(10 * HOUR) });

    let mut earlier = calm(at(NOON));
    drizzle(&mut earlier);
    earlier.windows[1] = window(at(NOON).plus(5 * HOUR), 6, 0.35);
    let brief = brief_at(NOON, &earlier, &no_warnings(at(NOON)));
    assert_eq!(brief.headline, Say::Showers { window: hours(NOON, 5, 11), chance: pct(35) });
    assert_eq!(brief.chance.map(|c| c.chance), Some(pct(35)));
}

#[test]
fn small_chances_add_up_until_dry_is_no_longer_true() {
    // Without windows, 4% an hour is anything from 4% to 20% over five hours, and up to 24% over six.
    let brief = brief_with(NOON, |near| odds(near, &[0.04; 48]));
    assert_eq!(brief.headline, Say::Dry { until: at(NOON).plus(5 * HOUR) });
    // Of rain, in the hours that the sentence calls dry.
    let chance = HeadlineChance { chance: pct(20), of: ChanceOf::Rain, window: hours(NOON, 0, 5) };
    assert_eq!(brief.chance, Some(chance));
}

#[test]
fn dry_stops_where_the_forecast_stops_knowing() {
    let mut near = calm(at(NOON));
    change(&mut near, 26..27, |h| h.rain = None);
    let brief = brief_at("2026-10-10T11:20:00Z", &near, &no_warnings(at("2026-10-10T11:20:00Z")));
    assert_eq!(
        brief.headline,
        Say::Dry { until: at(NOON).plus(26 * HOUR) },
        "18 waking hours are 26 hours here"
    );
    change(&mut near, 24..25, |h| h.rain = None);
    let brief = brief_at("2026-10-10T11:00:00Z", &near, &no_warnings(at(NOON)));
    assert_eq!(brief.headline, Say::Dry { until: at(NOON).plus(24 * HOUR) });
}

#[test]
fn nothing_promises_a_dry_spell_when_every_hour_is_doubtful() {
    let brief = brief_with(NOON, |near| odds(near, &[0.10, 0.10, 0.15, 0.10]));
    assert_eq!(brief.headline, Say::RainPossible { starts: hours(NOON, 0, 3), chance: pct(15) });
}

// Rain.

#[test]
fn rain_starts_within_a_range_that_the_hours_give() {
    // A fifth of the peak is 16%, and four fifths are 64%: between the fourth hour and the end of the sixth.
    let brief = brief_with(NOON, |near| odds(near, &[0.0, 0.0, 0.05, 0.10, 0.30, 0.55, 0.80, 0.70, 0.20]));
    assert_eq!(brief.headline, Say::RainLikely { starts: hours(NOON, 4, 7), chance: pct(80) });
    // Until the last hour that is likelier wet than not.
    let chance = HeadlineChance { chance: pct(80), of: ChanceOf::Rain, window: hours(NOON, 4, 8) };
    assert_eq!(brief.chance, Some(chance));
    assert_eq!(brief.valid_until, at("2026-10-10T11:10:00Z"), "the warnings check runs out first");
}

#[test]
fn no_start_is_tighter_than_two_hours() {
    let sudden = brief_with(NOON, |near| odds(near, &[0.0, 0.0, 0.0, 0.0, 0.9, 0.9, 0.0]));
    assert_eq!(sudden.headline, Say::RainLikely { starts: hours(NOON, 3, 5), chance: pct(90) });
    let now = brief_with(NOON, |near| odds(near, &[0.9, 0.9, 0.9, 0.9, 0.9, 0.9, 0.9, 0.0, 0.9]));
    assert_eq!(now.headline, Say::RainLikely { starts: hours(NOON, 0, 2), chance: pct(90) });
}

#[test]
fn the_chance_of_rain_is_the_highest_that_was_published_for_it() {
    let brief = brief_with(NOON, |near| {
        odds(near, &[0.0, 0.0, 0.0, 0.0, 0.6, 0.6, 0.6, 0.6, 0.6, 0.6]);
        near.windows.push(window(at(NOON).plus(4 * HOUR), 6, 0.95));
        near.windows.push(window(at(NOON).plus(20 * HOUR), 6, 1.0));
    });
    assert_eq!(brief.headline, Say::RainLikely { starts: hours(NOON, 3, 5), chance: pct(95) });
}

#[test]
fn unlikely_rain_is_possible_and_vague_rain_is_showers() {
    let once = brief_with(NOON, |near| odds(near, &[0.0, 0.0, 0.0, 0.0, 0.3, 0.4, 0.3]));
    assert_eq!(once.headline, Say::RainPossible { starts: hours(NOON, 4, 6), chance: pct(40) });
    let on_and_off =
        brief_with(NOON, |near| odds(near, &[0.0, 0.0, 0.3, 0.1, 0.1, 0.1, 0.4, 0.1, 0.1, 0.3, 0.0]));
    assert_eq!(on_and_off.headline, Say::Showers { window: hours(NOON, 2, 10), chance: pct(40) });
    let slow = brief_with(NOON, |near| odds(near, &[0.0, 0.2, 0.2, 0.2, 0.2, 0.3, 0.3, 0.4, 0.8]));
    assert_eq!(slow.headline, Say::Showers { window: hours(NOON, 1, 9), chance: pct(80) });
}

/// As at 54.10, -5.60 on 25 December 2026, where "showers on and off" stood for hours of 80 to 100% in a row.
#[test]
fn hours_of_likely_rain_are_not_showers_because_the_start_is_vague() {
    let vague = [0.0, 0.0, 0.25, 0.3, 0.3, 0.35, 0.4, 0.45];
    let then = |rest: &[f32]| brief_with(NOON, |near| odds(near, &[&vague[..], rest].concat())).headline;
    // A fifth of the peak is 18% and four fifths are 72%: between the second hour and the end of the tenth.
    let steady = then(&[0.55, 0.7, 0.9, 0.9, 0.8]);
    assert_eq!(steady, Say::RainLikely { starts: hours(NOON, 2, 11), chance: pct(90) });
    let with_a_break = then(&[0.55, 0.7, 0.9, 0.9, 0.5]);
    assert_eq!(with_a_break, Say::Showers { window: hours(NOON, 2, 11), chance: pct(90) });
}

/// As on Cairngorm on 26 December 2026: no version of the forecast was above freezing, and every wet hour was as
/// likely to bring snow.
#[test]
fn snow_is_not_told_again_as_rain() {
    let told = |rain_first: bool, snow: f64| {
        let brief = brief_with(NOON, |near| {
            change(near, 4..9, |h| (h.rain, h.snow) = (hourly(0.8), chance(snow)));
            near.windows.push(window(at(NOON).plus(4 * HOUR), 3, 0.9));
            if rain_first {
                change(near, 2..4, |h| h.rain = hourly(0.8));
            }
        });
        std::iter::once(brief.headline).chain(brief.beside).collect::<Vec<_>>()
    };
    let snow = |percent| Say::Snow { window: hours(NOON, 4, 9), chance: pct(percent) };
    let rain = |from, percent| Say::RainLikely { starts: hours(NOON, from, from + 2), chance: pct(percent) };
    let only_snow = told(false, 0.8);
    assert_eq!(only_snow[0], snow(80));
    assert!(matches!(only_snow[1..], [Say::Temperatures { .. }]), "{only_snow:?}");
    assert_eq!(told(true, 0.8)[..2], [snow(80), rain(1, 80)], "it rains before it snows");
    // Half of the time it is rain or sleet.
    assert_eq!(told(false, 0.4)[..2], [snow(40), rain(3, 90)]);
}

/// At 57.70, -5.30 on 27 December 2026 rain was said to start an hour before the snow turned into it. After hours of
/// snow it was said to start with the snow.
#[test]
fn rain_after_snow_starts_when_the_snow_turns_to_rain() {
    let brief = brief_with(NOON, |near| {
        change(near, 1..9, |h| (h.rain, h.snow) = (hourly(0.8), chance(0.8)));
        change(near, 9..11, |h| h.rain = hourly(0.8));
    });
    assert_eq!(brief.headline, Say::Snow { window: hours(NOON, 1, 9), chance: pct(80) });
    assert_eq!(brief.beside[0], Say::RainLikely { starts: hours(NOON, 8, 10), chance: pct(80) });
}

/// The sentence covers 12 waking hours, here until 8am. As at 51.70, -1.10 on 25 December 2026, where "showers, with a
/// 25% chance" ended an hour before rain of 89%.
#[test]
fn rain_is_not_cut_off_where_the_sentence_stops_looking() {
    let front = |near: &mut NearForecast| {
        change(near, 19..20, |h| h.rain = hourly(0.3));
        change(near, 20..21, |h| h.rain = hourly(0.7));
        change(near, 21..24, |h| h.rain = hourly(0.9));
    };
    let brief = brief_with(NOON, front);
    assert_eq!(brief.headline, Say::RainLikely { starts: hours(NOON, 19, 22), chance: pct(90) });
    assert_eq!(brief.chance.map(|c| c.window), Some(hours(NOON, 19, 24)));
    // From 7am it looks until 7pm. A window that ends there says more than its hours.
    let morning = "2026-10-10T06:00:00Z";
    let showers = brief_with(morning, |near| {
        change(near, 12..13, |h| h.rain = hourly(0.7));
        change(near, 13..16, |h| h.rain = hourly(0.9));
        near.windows.push(window(at(morning).plus(6 * HOUR), 6, 0.25));
    });
    assert_eq!(showers.headline, Say::RainLikely { starts: hours(morning, 12, 14), chance: pct(90) });
    // Nothing to tell yet: dry until it starts.
    let later = brief_with(NOON, |near| change(near, 21..24, |h| h.rain = hourly(0.9)));
    assert_eq!(later.headline, Say::Dry { until: at(NOON).plus(21 * HOUR) });
}

#[test]
fn a_likely_night_is_never_called_possible() {
    // As at 57.05, -3.04 on 25 December 2026: no waking hour is likely to be wet, but the night they follow is.
    let noon = "2026-12-10T12:00:00Z";
    let brief = brief_with(noon, |near| {
        change(near, 11..12, |h| h.rain = hourly(0.30));
        change(near, 12..19, |h| h.rain = hourly(0.35));
        change(near, 19..20, |h| h.rain = hourly(0.40));
        near.windows.push(window(at(noon).plus(12 * HOUR), 6, 0.80));
    });
    assert_eq!(brief.headline, Say::RainLikely { starts: hours(noon, 11, 13), chance: pct(80) });
}

#[test]
fn a_chance_that_reads_the_same_is_called_the_same() {
    let say = |p| brief_with(NOON, |near| odds(near, &[0.0, 0.0, 0.0, p])).headline;
    let starts = hours(NOON, 2, 4);
    // Shown as 20% and as 25%.
    assert!(matches!(say(0.224), Say::Dry { .. }));
    assert_eq!(say(0.226), Say::RainPossible { starts, chance: pct(25) });
    // Shown as 50% and as 55%.
    assert_eq!(say(0.524), Say::RainPossible { starts, chance: pct(50) });
    assert_eq!(say(0.526), Say::RainLikely { starts, chance: pct(55) });
}

#[test]
fn a_wet_window_without_a_wet_hour_is_showers_in_the_shortest_window() {
    let brief = brief_with(NOON, |near| {
        odds(near, &[0.3; 11]);
        for (from, period_h, p) in [(0, 11, 0.9), (1, 6, 0.55), (2, 6, 0.65), (4, 6, 0.60), (5, 3, 0.45)] {
            near.windows.push(window(at(NOON).plus(from * HOUR), period_h, p));
        }
    });
    assert_eq!(brief.headline, Say::Showers { window: hours(NOON, 2, 8), chance: pct(65) });
}

/// As at 55.30, -3.50 on 29 December 2026: "showers between midday and 3pm, 75%" said nothing of 4 to 7pm with 65%,
/// and whoever waited until 3pm would have got just as wet.
#[test]
fn showers_go_on_while_the_next_ones_are_as_likely() {
    let day = |windows: &[(i64, u8, f32)]| {
        let brief = brief_with(NOON, |near| {
            odds(near, &[0.3; 11]);
            for (from, period_h, p) in windows {
                near.windows.push(window(at(NOON).plus(from * HOUR), *period_h, *p));
            }
        });
        assert_eq!(brief.chance.map(|c| c.window.from), Some(at(NOON).plus(HOUR)));
        brief.headline
    };
    let showers = |to, percent| Say::Showers { window: hours(NOON, 1, to), chance: pct(percent) };
    // The next window begins an hour after the first one ends, and six hours that hold both are likelier still.
    assert_eq!(day(&[(1, 3, 0.75), (5, 3, 0.65), (2, 6, 0.85)]), showers(8, 85));
    assert_eq!(
        day(&[(1, 3, 0.65), (4, 3, 0.75), (7, 3, 0.55)]),
        showers(10, 75),
        "from the wettest, both ways"
    );
    assert_eq!(day(&[(1, 3, 0.75), (5, 3, 0.50)]), showers(4, 75));
    assert_eq!(day(&[(1, 3, 0.75), (7, 3, 0.65)]), showers(4, 75), "a break as long as a shower is a break");
}

#[test]
fn rain_that_stops_soon_is_easing_unless_that_would_be_a_comfort() {
    // It is below four fifths of the peak from the second hour and below a fifth from the fourth.
    let wet = |near: &mut NearForecast| odds(near, &[0.9, 0.85, 0.5, 0.3, 0.1, 0.0]);
    let brief = brief_with(NOON, wet);
    assert_eq!(brief.headline, Say::RainEasing { ends: hours(NOON, 2, 4) });
    assert_eq!(brief.chance, None);

    let windy = brief_with(NOON, |near| {
        wet(near);
        change(near, 9..10, |h| h.gust_ms = exactly(22.0));
    });
    assert_eq!(windy.headline, Say::StrongWind { gust_ms: 22.0, peak: at(NOON).plus(9 * HOUR) });
    assert_eq!(windy.beside[0], Say::RainLikely { starts: hours(NOON, 0, 2), chance: pct(90) });

    let more_later = brief_with(NOON, |near| {
        wet(near);
        change(near, 9..10, |h| h.rain = hourly(0.3));
    });
    assert_eq!(more_later.headline, Say::RainLikely { starts: hours(NOON, 0, 2), chance: pct(90) });
}

#[test]
fn rain_that_stops_tonight_is_not_easing_yet() {
    let brief = brief_with(NOON, |near| odds(near, &[0.9; 8]));
    assert_eq!(brief.headline, Say::RainLikely { starts: hours(NOON, 0, 2), chance: pct(90) });
}

#[test]
fn rain_in_every_waking_hour_is_a_wet_day() {
    let morning = "2026-10-10T06:30:00Z";
    // The published day says that it is wet but not heavy.
    let wet = |near: &mut NearForecast| {
        odds(near, &[0.7; 17]);
        near.windows.push(window(at(morning).hour_floor(), 24, 0.7));
    };
    let brief = brief_with(morning, wet);
    assert_eq!(brief.headline, Say::WetAllDay { day: at("2026-10-10T06:00:00Z"), chance: pct(70) });
    let one_dry_hour = brief_with(morning, |near| {
        wet(near);
        change(near, 9..10, |h| h.rain = hourly(0.4));
    });
    assert_eq!(one_dry_hour.headline, Say::RainLikely { starts: hours(morning, 0, 2), chance: pct(70) });
    // Five waking hours are left at 6pm.
    let evening = "2026-10-10T17:00:00Z";
    let rest = brief_with(evening, |near| odds(near, &[0.7, 0.7, 0.7, 0.7, 0.7, 0.4, 0.4, 0.4]));
    assert_eq!(rest.headline, Say::RainLikely { starts: hours(evening, 0, 2), chance: pct(70) });
}

#[test]
fn rain_while_people_sleep_matters_less() {
    let evening = "2026-10-10T20:00:00Z";
    let night_rain = |near: &mut NearForecast| odds(near, &[0.0, 0.0, 0.0, 0.0, 0.0, 0.9, 0.9, 0.0]);
    let brief = brief_with(evening, night_rain);
    assert_eq!(brief.headline, Say::Dry { until: at("2026-10-11T01:00:00Z") });

    let wet_tomorrow = brief_with(evening, |near| {
        night_rain(near);
        change(near, 15..16, |h| h.rain = hourly(0.3));
    });
    assert_eq!(wet_tomorrow.headline, Say::RainPossible { starts: hours(evening, 14, 16), chance: pct(30) });

    let small_hours = "2026-10-11T02:00:00Z";
    let awake_now = brief_with(small_hours, |near| {
        odds(near, &[0.9, 0.9, 0.9]);
        change(near, 12..13, |h| h.rain = hourly(0.9));
    });
    let starts = hours(small_hours, 0, 2);
    assert_eq!(awake_now.headline, Say::RainLikely { starts, chance: pct(90) }, "whoever asks at 3am is up");

    let at_bedtime = brief_with("2026-10-10T23:00:00Z", |near| odds(near, &[0.0, 0.0, 0.9, 0.0]));
    let starts = hours("2026-10-10T23:00:00Z", 1, 3);
    assert_eq!(at_bedtime.headline, Say::RainLikely { starts, chance: pct(90) }, "too soon to call it dry");
}

// Danger.

fn high(p90: f32) -> Option<Spread> {
    Some(Spread { p10: 5.0, p25: 5.0, p50: 5.0, p75: 5.0, p90 })
}

#[test]
fn a_dry_day_with_a_danger_leads_with_the_danger() {
    let spoil = |edit: Edit| brief_with(NOON, |near| change(near, 3..5, edit));
    let afternoon = hours(NOON, 3, 5);
    let peak = afternoon.from;
    let cases: [(Edit, Say); 8] = [
        (|h| h.snow = chance(0.4), Say::Snow { window: afternoon, chance: pct(40) }),
        (
            |h| h.rain = RainOdds::new(1, vec![(0.1, 0.12), (12.0, 0.11)]),
            Say::HeavyRain { window: afternoon, chance: Some(pct(10)) },
        ),
        (|h| h.lightning = chance(0.06), Say::Thunder { window: afternoon, chance: pct(5) }),
        (|h| h.gust_ms = high(24.0), Say::StrongWind { gust_ms: 24.0, peak }),
        (|h| h.temp_c = exactly(-1.0), Say::Ice { night: peak, chance: pct(75) }),
        (|h| h.visibility_m = exactly(90.0), Say::Fog { window: afternoon, chance: Some(pct(95)) }),
        (|h| (h.feels_c, h.temp_c) = (exactly(33.0), exactly(29.4)), Say::Heat { high_c: 29, day: peak }),
        (|h| h.feels_c = exactly(-9.6), Say::Cold { feels_c: -10, day: peak }),
    ];
    for (edit, expected) in cases {
        let brief = spoil(edit);
        assert_eq!(brief.headline, expected);
        assert!(
            !brief.headline.reassures() && !brief.beside.iter().any(Say::reassures),
            "{:?}",
            brief.beside
        );
    }
}

#[test]
fn a_danger_with_a_short_break_is_one_stretch() {
    let foggy = |hours: [usize; 2]| {
        brief_with(NOON, move |near| {
            for hour in hours {
                change(near, hour..hour + 1, |h| h.visibility_m = exactly(90.0));
            }
        })
        .headline
    };
    assert_eq!(foggy([3, 6]), Say::Fog { window: hours(NOON, 3, 7), chance: Some(pct(95)) });
    assert_eq!(foggy([3, 7]), Say::Fog { window: hours(NOON, 3, 4), chance: Some(pct(95)) });
}

/// Dangers are looked for in the next 24 hours, which is not when they end. At 56.90, -4.10 on 25 December 2026 fog
/// lasted "until about 4pm tomorrow", and three hours later "until about 7pm tomorrow".
#[test]
fn a_danger_ends_when_it_ends() {
    let foggy = |hours: std::ops::Range<usize>| {
        brief_with(NOON, |near| {
            change(near, hours.clone(), |h| h.visibility_m = exactly(150.0));
            change(near, 26..27, |h| h.visibility_m = exactly(150.0));
        })
        .headline
    };
    let fog = |to| Say::Fog { window: hours(NOON, 20, to), chance: Some(pct(95)) };
    assert_eq!(foggy(20..30), fog(30));
    assert_eq!(foggy(20..24), fog(27), "a short break is still one stretch");
    assert_eq!(foggy(20..23), fog(23));
    assert!(matches!(foggy(24..30), Say::Dry { .. }), "it begins too late to lead");
    let windy = brief_with(NOON, |near| {
        change(near, 22..24, |h| h.gust_ms = exactly(22.0));
        change(near, 24..26, |h| h.gust_ms = exactly(30.0));
    });
    let peak = at(NOON).plus(22 * HOUR);
    assert_eq!(windy.headline, Say::StrongWind { gust_ms: 22.0, peak }, "the worst of the next 24 hours");
}

/// As at 52.90, -3.80 on 29 December 2026: snow "between midnight and 2pm tomorrow, with a 15% chance" began just
/// inside the next 24 hours, and an hour in the middle of it had 60%.
#[test]
fn a_danger_has_the_chance_of_all_the_hours_it_names() {
    let snow = brief_with(NOON, |near| {
        change(near, 22..25, |h| h.snow = chance(0.15));
        change(near, 25..30, |h| h.snow = chance(0.6));
    });
    assert_eq!(snow.headline, Say::Snow { window: hours(NOON, 22, 30), chance: pct(60) });
    // Ice is told a night at a time, so tomorrow's hard frost is no part of tonight's chance.
    let ice = brief_with(NOON, |near| {
        change(near, 14..24, |h| h.temp_c = exactly(-1.0));
        change(near, 24..44, |h| h.temp_c = exactly(-5.0));
    });
    assert!(matches!(ice.headline, Say::Ice { .. }));
    assert_eq!(ice.chance.map(|c| (c.of, c.window)), Some((ChanceOf::Ice, hours(NOON, 14, 24))));
}

#[test]
fn a_small_danger_soon_does_not_hide_a_big_one_later() {
    // The Met Office gave 11% and then up to 94% for snow at 56.34, -4.63 on 25 December 2026.
    let snow = brief_with(NOON, |near| {
        change(near, 3..4, |h| h.snow = chance(0.11));
        change(near, 18..21, |h| h.snow = chance(0.94));
    });
    let snows = |from, to, percent| Say::Snow { window: hours(NOON, from, to), chance: pct(percent) };
    assert_eq!(
        (snow.headline, snow.chance.map(|c| (c.of, c.chance))),
        (snows(18, 21, 95), Some((ChanceOf::Snow, pct(95))))
    );
    assert_eq!(snow.beside[0], snows(3, 4, 10), "the first one is still told");

    let wind = brief_with(NOON, |near| {
        change(near, 2..3, |h| h.gust_ms = exactly(21.0));
        change(near, 20..21, |h| h.gust_ms = exactly(30.0));
    });
    let gusts = |gust_ms, hour| Say::StrongWind { gust_ms, peak: at(NOON).plus(hour * HOUR) };
    assert_eq!((wind.headline, &wind.beside[0]), (gusts(30.0, 20), &gusts(21.0, 2)));

    let same_day = brief_with(NOON, |near| {
        change(near, 2..3, |h| h.gust_ms = exactly(21.0));
        change(near, 9..10, |h| h.gust_ms = exactly(30.0));
    });
    assert_eq!(same_day.headline, gusts(30.0, 9));
    assert!(!same_day.beside.contains(&gusts(21.0, 2)), "a day has one strongest gust");
}

/// The forecast still holds the hour or two before now. "Hot today, reaching 32°C" stood above "between 25 and 30°C
/// today" once the hottest hour was over.
#[test]
fn heat_is_for_the_rest_of_today() {
    let mut near = calm(at(NOON));
    for (hour, c) in [(0, 32.0), (1, 31.0), (2, 30.0), (3, 25.0)] {
        change(&mut near, hour..hour + 1, |h| (h.temp_c, h.feels_c) = (exactly(c), exactly(c + 1.0)));
    }
    let now = "2026-10-10T12:20:00Z";
    let brief = brief_at(now, &near, &no_warnings(at(now)));
    assert_eq!(brief.headline, Say::Heat { high_c: 31, day: at(now).hour_floor() });
    assert!(brief.beside.contains(&Say::Temperatures { low_c: 12, high_c: 31, day: at(now) }));
}

#[test]
fn one_night_of_ice_is_told_once() {
    let ice = |now: &str, first: usize, second: usize| {
        let brief = brief_with(now, |near| {
            change(near, first..first + 1, |h| h.temp_c = exactly(-1.0));
            change(near, second..second + 1, |h| h.temp_c = exactly(-3.0));
        });
        let told = std::iter::once(brief.headline).chain(brief.beside);
        told.filter(|say| matches!(say, Say::Ice { .. })).collect::<Vec<_>>()
    };
    let night = |t| Say::Ice { night: at(t), chance: pct(95) };
    // 6pm, and worse at 1am.
    assert_eq!(ice("2026-12-10T16:00:00Z", 2, 9), [night("2026-12-10T23:59:59Z")]);
    // At 1am, and worse at 11pm: that is another night.
    let both = [night("2026-12-10T23:00:00Z"), night("2026-12-10T01:00:00Z")];
    assert_eq!(ice("2026-12-10T01:00:00Z", 0, 22), both);
    // At 1pm, and worse at 10pm: the words for the night leave the afternoon out.
    let both =
        [night("2026-12-10T22:00:00Z"), Say::Ice { night: at("2026-12-10T13:00:00Z"), chance: pct(75) }];
    assert_eq!(ice("2026-12-10T10:00:00Z", 3, 12), both);
}

/// The forecast of 25 December 2026 had places that froze from the afternoon to the next morning, worst at 4pm.
#[test]
fn an_icy_afternoon_does_not_hide_the_night_after_it() {
    let midday = "2026-12-10T12:00:00Z";
    let mut near = calm(at(midday));
    change(&mut near, 3..19, |h| h.temp_c = exactly(-3.0));
    change(&mut near, 4..5, |h| h.temp_c = exactly(-4.0));
    change(&mut near, 9..10, |h| h.temp_c = exactly(-3.5));
    let brief = brief_at(midday, &near, &warnings(WarningStatus::NotConfigured, None));
    let ice = |t| Say::Ice { night: at(t), chance: pct(95) };
    assert_eq!(brief.headline, ice("2026-12-10T16:00:00Z"));
    assert!(brief.beside.contains(&ice("2026-12-10T21:00:00Z")), "{:?}", brief.beside);
    // "This afternoon" stops being true at 6pm, however long the frost lasts.
    assert_eq!(brief.valid_until, at("2026-12-10T18:00:00Z"));
}

#[test]
fn a_gale_leads_over_a_slim_chance_of_thunder() {
    let brief = brief_with(NOON, |near| {
        change(near, 3..4, |h| (h.lightning, h.gust_ms) = (chance(0.06), exactly(31.0)));
    });
    assert_eq!(brief.headline, Say::StrongWind { gust_ms: 31.0, peak: at(NOON).plus(3 * HOUR) });
    assert_eq!(brief.beside[0], Say::Thunder { window: hours(NOON, 3, 4), chance: pct(5) });
}

#[test]
fn an_official_warning_leads_whatever_else_there_is() {
    let warned = Warnings {
        active: vec!["Yellow warning of wind".into()],
        active_until: Some(at("2026-10-10T18:00:00Z")),
        ..warnings(WarningStatus::Stale, None)
    };
    let mut near = calm(at(NOON));
    let dry = brief_at(NOON, &near, &warned);
    assert_eq!((dry.headline, dry.chance), (Say::WarningInForce, None));
    assert_eq!(dry.valid_until, at("2026-10-10T18:00:00Z"));
    assert_eq!(dry.beside[0], Say::WarningsUnchecked);

    change(&mut near, 5..6, |h| h.gust_ms = exactly(25.0));
    odds(&mut near, &[0.0, 0.0, 0.9]);
    let wild = brief_at(NOON, &near, &warned);
    assert_eq!(wild.headline, Say::WarningInForce);
    assert_eq!(wild.beside[0], Say::StrongWind { gust_ms: 25.0, peak: at(NOON).plus(5 * HOUR) });
    assert_eq!(wild.beside[1], Say::RainLikely { starts: hours(NOON, 1, 3), chance: pct(90) });
}

#[test]
fn a_slim_danger_does_not_hide_likely_rain() {
    let storm = |p| {
        brief_with(NOON, move |near| {
            odds(near, &[0.0, 0.0, 0.9, 0.9]);
            change(near, 3..4, |h| h.lightning = chance(p));
        })
    };
    let (rain, thunder) = (Say::RainLikely { starts: hours(NOON, 1, 3), chance: pct(90) }, hours(NOON, 3, 4));
    let slim = storm(0.10);
    assert_eq!((&slim.headline, slim.chance.map(|c| c.chance)), (&rain, Some(pct(90))));
    assert_eq!(slim.beside[0], Say::Thunder { window: thunder, chance: pct(10) });
    let fat = storm(0.40);
    assert_eq!(
        (fat.headline, fat.chance.map(|c| c.chance)),
        (Say::Thunder { window: thunder, chance: pct(40) }, Some(pct(40)))
    );
    assert_eq!(fat.beside[0], rain);
}

#[test]
fn tonight_is_a_moment_before_midnight() {
    let frosty = |now: &str, from: usize| {
        brief_with(now, move |near| change(near, from..from + 3, |h| h.temp_c = exactly(-3.0))).headline
    };
    // 8pm, and it freezes at 4am.
    assert_eq!(
        frosty("2026-12-10T20:00:00Z", 8),
        Say::Ice { night: at("2026-12-10T23:59:59Z"), chance: pct(95) }
    );
    // 1am, and it freezes at 4am.
    assert_eq!(
        frosty("2026-12-10T01:00:00Z", 3),
        Say::Ice { night: at("2026-12-10T01:00:00Z"), chance: pct(95) }
    );
}

// Not knowing.

#[test]
fn a_dry_day_that_nobody_can_vouch_for_leads_with_what_is_missing() {
    let brief = brief_with(NOON, |near| change(near, 5..6, |h| h.lightning = None));
    assert_eq!(brief.headline, Say::Missing { input: Input::Lightning });
    assert!(!brief.beside.contains(&brief.headline), "said twice");
    let blind = brief_with(NOON, |near| {
        change(near, 0..72, |h| (h.snow, h.lightning, h.rain) = (None, None, None));
    });
    assert_eq!(blind.headline, Say::Missing { input: Input::Rain }, "rain first");
    assert_eq!(blind.beside[0], Say::Missing { input: Input::Snow });
    assert_eq!(blind.beside[1], Say::Missing { input: Input::Lightning });
}

#[test]
fn no_hours_mean_no_forecast() {
    let none = brief_with(NOON, |near| near.hours.clear());
    assert_eq!((none.headline, none.chance), (Say::NoForecast, None));
    assert!(none.days.is_empty());
    let mut yesterday = calm(at("2026-10-07T00:00:00Z"));
    yesterday.hours.truncate(48);
    let past = brief_at(NOON, &yesterday, &no_warnings(at(NOON)));
    assert_eq!(past.headline, Say::NoForecast);
}

#[test]
fn what_makes_it_worth_less_stands_beside_it() {
    let mut near = calm(at(NOON));
    assert!(matches!(brief_at(NOON, &near, &no_warnings(at(NOON))).beside[..], [Say::Temperatures { .. }]));

    near.missing = vec![Input::Uv, Input::Pressure, Input::Uv];
    near.calibrated = false;
    near.oldest_at = at(NOON).plus(-12 * HOUR - 1);
    let expected = [
        Say::Missing { input: Input::Uv },
        Say::Missing { input: Input::Pressure },
        Say::OldForecast { hours: 12 },
        Say::Uncalibrated,
        Say::WarningsUnchecked,
    ];
    let brief = brief_at(NOON, &near, &warnings(WarningStatus::Stale, None));
    assert_eq!(brief.beside[..5], expected);

    near.oldest_at = at(NOON).plus(-12 * HOUR);
    near.issued_at = at(NOON).plus(-6 * HOUR);
    let brief = brief_at(NOON, &near, &no_warnings(at(NOON)));
    assert!(!brief.beside.iter().any(|say| matches!(say, Say::OldForecast { .. })), "not old yet");
    near.issued_at = at(NOON).plus(-6 * HOUR - 1);
    let brief = brief_at(NOON, &near, &no_warnings(at(NOON)));
    assert!(brief.beside.contains(&Say::OldForecast { hours: 12 }), "nothing new came for 6 hours");
}

#[test]
fn having_no_warnings_source_is_not_a_check_that_failed() {
    let nobody_to_ask = Say::NoWarningsSource { issuer: "Testland Weather".into() };
    let said = |status, checked_at| {
        let brief = brief_at(NOON, &calm(at(NOON)), &warnings(status, checked_at));
        (brief.beside.contains(&nobody_to_ask), brief.beside.contains(&Say::WarningsUnchecked))
    };
    assert_eq!(said(WarningStatus::NotConfigured, None), (true, false));
    for checked_at in [None, Some(at(NOON))] {
        assert_eq!(said(WarningStatus::Stale, checked_at), (false, true), "{checked_at:?}");
    }
    assert_eq!(said(WarningStatus::Clear, Some(at(NOON))), (false, false));
}

#[test]
fn a_warnings_check_that_got_too_old_is_no_check() {
    let near = calm(at(NOON));
    let says_so = |minutes: i64| {
        let checked = no_warnings(at(NOON).plus(-60 * minutes));
        brief_at(NOON, &near, &checked).beside.contains(&Say::WarningsUnchecked)
    };
    assert!(!says_so(9));
    assert!(says_so(10), "it silences the jokes, so the screen says why");
}

#[test]
fn temperatures_are_for_the_rest_of_today_or_for_tomorrow() {
    let spoiled = |now: &str| {
        brief_with(now, |near| {
            for hour in &mut near.hours {
                let is_today = hour.at < at("2026-10-10T23:00:00Z");
                hour.temp_c = exactly(if is_today { 9.6 } else { 14.4 });
            }
        })
        .beside
    };
    let (noon, nine) = ("2026-10-10T11:00:00Z", "2026-10-10T20:00:00Z");
    assert!(spoiled(noon).contains(&Say::Temperatures { low_c: 10, high_c: 10, day: at(noon) }));
    let tomorrow = at("2026-10-10T23:00:00Z");
    assert!(spoiled(nine).contains(&Say::Temperatures { low_c: 14, high_c: 14, day: tomorrow }));
    let two_am = "2026-10-10T01:00:00Z";
    let today = Say::Temperatures { low_c: 10, high_c: 10, day: at(two_am) };
    assert!(spoiled(two_am).contains(&today), "the day has hardly begun");
}

// How long the words last.

#[test]
fn words_last_until_the_first_thing_that_ends_them() {
    let nobody_checks = warnings(WarningStatus::NotConfigured, None);
    let until = |spoil: &dyn Fn(&mut NearForecast), warnings: &Warnings| {
        let mut near = calm(at(NOON));
        spoil(&mut near);
        brief_at(NOON, &near, warnings).valid_until
    };
    let midnight = at("2026-10-10T23:00:00Z");
    assert_eq!(until(&|_| {}, &nobody_checks), midnight, "local midnight");
    let checked = no_warnings(at(NOON).plus(-120));
    assert_eq!(until(&|_| {}, &checked), at(NOON).plus(480), "ten minutes after the check");
    let too_late = no_warnings(at(NOON).plus(-600));
    assert_eq!(until(&|_| {}, &too_late), midnight, "it was too old to begin with");
    let rain = |near: &mut NearForecast| odds(near, &[0.0, 0.0, 0.0, 0.9]);
    assert_eq!(until(&rain, &nobody_checks), at(NOON).plus(4 * HOUR), "by then it has started");
    let gusts = |near: &mut NearForecast| change(near, 3..9, |h| h.gust_ms = exactly(22.0));
    assert_eq!(until(&gusts, &nobody_checks), at(NOON).plus(4 * HOUR), "after the peak");
}

// The real thing.

/// What the Met Office published for the Royal Observatory at 09:45 UTC on 25 December 2026, read with h5py.
fn recorded() -> NearForecast {
    serde_json::from_str(include_str!("fixtures/greenwich_20261225T0945Z.json")).unwrap()
}

/// Expected values were worked out from the file by hand and in Python, not with this engine.
#[test]
fn a_real_christmas_morning_in_greenwich() {
    let (now, near) = ("2026-12-25T10:15:00Z", recorded());
    let clear = no_warnings(at(now));
    assert_eq!(mood(scene(now), Some(&near), &clear, false), Mood::Witty);
    let nobody_checks = warnings(WarningStatus::NotConfigured, None);
    // Gusts reach 15.2 m/s in the last hour, which is well short of the limit.
    assert_eq!(mood(scene(now), Some(&near), &nobody_checks, false), Mood::Witty);

    let brief = brief_at(now, &near, &clear);
    // The 24-hour window has 5.1% for 0.2 mm, and the two hours after it have none.
    assert_eq!(brief.headline, Say::Dry { until: at("2026-12-26T12:00:00Z") });
    assert_eq!(brief.chance.map(|c| c.chance), Some(pct(5)));
    let day = at(now);
    assert_eq!(brief.beside, [Say::Temperatures { low_c: 12, high_c: 13, day }]);
    let days: Vec<_> = brief.days.iter().map(|d| (d.date.as_str(), d.low_c, d.high_c, d.rain)).collect();
    assert_eq!(
        days,
        [("2026-12-25", Some(12), Some(13), Some(pct(5))), ("2026-12-26", Some(7), Some(12), None)]
    );
}

#[test]
fn the_same_forecast_a_day_later_admits_what_it_lacks() {
    let (now, near) = ("2026-12-26T09:15:00Z", recorded());
    let brief = brief_at(now, &near, &no_warnings(at(now)));
    // 35% at 3pm, then 81% at 4pm.
    let starts = Between::new(at("2026-12-26T15:00:00Z"), at("2026-12-26T17:00:00Z"));
    assert_eq!(brief.headline, Say::RainLikely { starts, chance: pct(80) });
    // 20.2 m/s at 3pm has a 1 in 10 chance, so it gives way to the rain.
    assert_eq!(brief.beside[0], Say::StrongWind { gust_ms: 20.188, peak: at("2026-12-26T15:00:00Z") });
    for input in [Input::Snow, Input::Lightning, Input::Visibility, Input::FeelsLike] {
        assert!(brief.beside.contains(&Say::Missing { input }), "{input:?}");
    }
    assert!(brief.beside.contains(&Say::OldForecast { hours: 24 }));
}
