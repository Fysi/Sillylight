//! Every expected phrase here was written by hand from the UTC time and the published dates of the clock change.
#![allow(clippy::unwrap_used)]

mod common;

use common::{pct, plain, span, utc};
use sl_core::{Between, Say};

/// 9am on Tuesday 10 November 2026.
const TUESDAY: &str = "2026-11-10T09:00:00Z";

fn dry(now: &str, until: &str) -> String {
    let text = plain(now, Say::Dry { until: utc(until) });
    text.strip_prefix("Dry until ").unwrap().strip_suffix('.').unwrap().to_owned()
}

/// The exact stretch, as in "from 2 to 5pm today".
fn stretch(now: &str, b: Between) -> String {
    let text = plain(now, Say::SunToday { window: b });
    text.strip_prefix("This spot gets sun ")
        .unwrap()
        .strip_suffix(", if the clouds allow.")
        .unwrap()
        .to_owned()
}

/// The stretch in as few words as it needs.
fn easing(now: &str, b: Between) -> String {
    let text = plain(now, Say::RainEasing { ends: b });
    text.strip_prefix("The rain should ease off ").unwrap().strip_suffix('.').unwrap().to_owned()
}

fn frost(now: &str, night: &str) -> String {
    let text = plain(now, Say::Ice { night: utc(night), chance: pct(40) });
    let night = text.strip_prefix("There is a 40% chance the ground freezes ").unwrap();
    night.strip_suffix(", which turns wet roads and pavements icy.").unwrap().to_owned()
}

#[test]
fn single_times() {
    for (until, words) in [
        ("2026-11-10T15:00:00Z", "about 3pm today"),
        ("2026-11-10T15:20:59Z", "about 3:20pm today"),
        ("2026-11-10T12:00:00Z", "about midday today"),
        ("2026-11-10T12:05:00Z", "about 12:05pm today"),
        ("2026-11-10T18:00:00Z", "about 6pm tonight"),
        ("2026-11-11T00:00:00Z", "midnight tonight"),
        ("2026-11-11T00:30:00Z", "about 12:30am tomorrow"),
        ("2026-11-11T20:00:00Z", "about 8pm tomorrow"),
        ("2026-11-12T00:00:00Z", "midnight tomorrow night"),
        ("2026-11-14T00:00:00Z", "midnight on Friday night"),
        ("2026-11-16T11:00:00Z", "about 11am on Monday"),
        ("2026-11-17T11:00:00Z", "about 11am on 17 November"),
        ("2026-11-10T00:00:00Z", "midnight last night"),
        ("2026-11-09T21:00:00Z", "about 9pm last night"),
        ("2026-11-09T15:00:00Z", "about 3pm yesterday"),
    ] {
        assert_eq!(dry(TUESDAY, until), words, "{until}");
    }
}

#[test]
fn stretches() {
    for (from, to, words) in [
        ("2026-11-10T14:00:00Z", "2026-11-10T17:00:00Z", "from 2 to 5pm today"),
        ("2026-11-10T10:20:00Z", "2026-11-10T11:05:00Z", "from 10:20 to 11:05am today"),
        ("2026-11-10T11:00:00Z", "2026-11-10T14:00:00Z", "from 11am to 2pm today"),
        ("2026-11-10T10:00:00Z", "2026-11-10T12:00:00Z", "from 10am to midday today"),
        ("2026-11-10T12:00:00Z", "2026-11-10T15:00:00Z", "from midday to 3pm today"),
        ("2026-11-10T19:00:00Z", "2026-11-10T22:00:00Z", "from 7 to 10pm tonight"),
        ("2026-11-10T21:00:00Z", "2026-11-11T00:00:00Z", "from 9pm to midnight tonight"),
        ("2026-11-10T22:00:00Z", "2026-11-11T02:00:00Z", "from 10pm tonight to 2am tomorrow"),
        ("2026-11-11T00:00:00Z", "2026-11-11T03:00:00Z", "from midnight to 3am tomorrow"),
        ("2026-11-13T22:00:00Z", "2026-11-14T02:00:00Z", "from 10pm on Friday to 2am on Saturday"),
        ("2026-11-20T09:00:00Z", "2026-11-20T10:00:00Z", "from 9 to 10am on 20 November"),
        ("2026-11-14T00:00:00Z", "2026-11-15T00:00:00Z", "all day on Saturday"),
    ] {
        assert_eq!(stretch(TUESDAY, span(from, to)), words, "{from}");
    }
}

#[test]
fn short_words_only_when_they_fit_exactly() {
    for (from, to, words) in [
        ("2026-11-10T12:00:00Z", "2026-11-10T18:00:00Z", "this afternoon"),
        ("2026-11-10T18:00:00Z", "2026-11-11T00:00:00Z", "this evening"),
        ("2026-11-11T18:00:00Z", "2026-11-12T00:00:00Z", "tomorrow evening"),
        ("2026-11-14T06:00:00Z", "2026-11-14T12:00:00Z", "on Saturday morning"),
        ("2026-11-24T06:00:00Z", "2026-11-24T12:00:00Z", "on the morning of 24 November"),
        ("2026-11-11T00:00:00Z", "2026-11-12T00:00:00Z", "tomorrow"),
        ("2026-11-11T00:00:00Z", "2026-11-11T01:00:00Z", "just after midnight tonight"),
        ("2026-11-14T00:00:00Z", "2026-11-14T01:00:00Z", "just after midnight on Friday night"),
        ("2026-11-10T13:00:00Z", "2026-11-10T18:00:00Z", "between 1 and 6pm today"),
        ("2026-11-10T12:00:00Z", "2026-11-11T18:00:00Z", "between midday today and 6pm tomorrow"),
    ] {
        assert_eq!(easing(TUESDAY, span(from, to)), words, "{from}");
    }
}

#[test]
fn something_under_way_is_said_by_its_end() {
    let window = span("2026-11-10T07:00:00Z", "2026-11-10T11:00:00Z");
    let fog = |now| plain(now, Say::Fog { window, chance: None });
    assert_eq!(fog("2026-11-10T06:59:59Z"), "There is a risk of fog between 7 and 11am today.");
    assert_eq!(fog("2026-11-10T07:00:00Z"), "There is a risk of fog until about 11am today.");
    assert_eq!(fog("2026-11-10T11:00:00Z"), "There is a risk of fog between 7 and 11am today.");
}

#[test]
fn nights() {
    for (now, night, words) in [
        (TUESDAY, "2026-11-10T22:00:00Z", "tonight"),
        (TUESDAY, "2026-11-11T00:00:00Z", "tonight"),
        (TUESDAY, "2026-11-11T06:00:00Z", "tonight"),
        (TUESDAY, "2026-11-11T22:00:00Z", "tomorrow night"),
        (TUESDAY, "2026-11-14T03:00:00Z", "on Friday night"),
        (TUESDAY, "2026-11-28T03:00:00Z", "on the night of 27 November"),
        (TUESDAY, "2026-11-10T07:00:00Z", "this morning"),
        (TUESDAY, "2026-11-09T23:00:00Z", "last night"),
        // Still up at 2am: the night that is going on is "tonight", and the next one needs its name.
        ("2026-11-10T02:00:00Z", "2026-11-09T23:00:00Z", "tonight"),
        ("2026-11-10T02:00:00Z", "2026-11-10T06:00:00Z", "tonight"),
        ("2026-11-10T02:00:00Z", "2026-11-10T22:00:00Z", "on Tuesday night"),
        ("2026-11-10T02:00:00Z", "2026-11-11T05:00:00Z", "on Tuesday night"),
    ] {
        assert_eq!(frost(now, night), words, "{night} seen from {now}");
    }
}

/// People drive home at 4pm, and would take "tonight" for later. The first frost names the night all the same: its
/// time is when the first frosty hour begins.
#[test]
fn ice_in_the_afternoon_is_not_tonight() {
    for (now, ice, words) in [
        (TUESDAY, "2026-11-10T11:59:59Z", "this morning"),
        (TUESDAY, "2026-11-10T12:00:00Z", "this afternoon"),
        (TUESDAY, "2026-11-10T17:59:59Z", "this afternoon"),
        (TUESDAY, "2026-11-10T18:00:00Z", "tonight"),
        (TUESDAY, "2026-11-11T14:00:00Z", "tomorrow afternoon"),
        (TUESDAY, "2026-11-14T14:00:00Z", "on Saturday afternoon"),
        ("2026-11-10T02:00:00Z", "2026-11-10T14:00:00Z", "this afternoon"),
    ] {
        assert_eq!(frost(now, ice), words, "{ice} seen from {now}");
    }
    let first = Say::FirstFrost { night: utc("2026-11-11T16:00:00Z"), chance: pct(60) };
    let said = "The first frost of the season is likely tomorrow night, with a 60% chance.";
    assert_eq!(plain(TUESDAY, first), said);
}

/// What is said of today is only about what is left of it.
#[test]
fn after_midday_today_is_the_rest_of_it() {
    let (today, tomorrow) = ("2026-11-10T20:00:00Z", "2026-11-11T12:00:00Z");
    let temps = |now, low_c, day| plain(now, Say::Temperatures { low_c, high_c: 9, day: utc(day) });
    let wet = |now, day| plain(now, Say::WetAllDay { day: utc(day), chance: pct(80) });
    assert_eq!(temps("2026-11-10T11:59:59Z", 9, today), "About 9°C all day today.");
    assert_eq!(temps("2026-11-10T12:00:00Z", 9, today), "About 9°C for the rest of today.");
    assert_eq!(temps("2026-11-10T11:59:59Z", 7, today), "Between 7 and 9°C today.");
    assert_eq!(temps("2026-11-10T15:00:00Z", 7, today), "Between 7 and 9°C for the rest of today.");
    assert_eq!(temps("2026-11-10T20:00:00Z", 9, tomorrow), "About 9°C all day tomorrow.");
    assert_eq!(temps("2026-11-10T20:00:00Z", 7, tomorrow), "Between 7 and 9°C tomorrow.");
    assert_eq!(wet("2026-11-10T07:00:00Z", today), "Wet all day today, with an 80% chance of rain.");
    assert_eq!(wet("2026-11-10T16:00:00Z", today), "Wet for the rest of today, with an 80% chance of rain.");
    assert_eq!(wet("2026-11-10T16:00:00Z", tomorrow), "Wet all day tomorrow, with an 80% chance of rain.");
}

#[test]
fn around_midnight_the_day_changes_with_the_clock_on_the_wall() {
    let window = span("2026-11-11T02:00:00Z", "2026-11-11T05:00:00Z");
    assert_eq!(stretch("2026-11-10T23:59:59Z", window), "from 2 to 5am tomorrow");
    assert_eq!(stretch("2026-11-11T00:00:00Z", window), "from 2 to 5am today");
    // In summer the day turns an hour before UTC does.
    let window = span("2026-07-02T01:00:00Z", "2026-07-02T04:00:00Z");
    assert_eq!(stretch("2026-07-01T22:59:59Z", window), "from 2 to 5am tomorrow");
    assert_eq!(stretch("2026-07-01T23:00:00Z", window), "from 2 to 5am today");
}

#[test]
fn what_is_still_to_come_is_never_last_night() {
    let first_hour = span("2026-11-11T00:00:00Z", "2026-11-11T01:00:00Z");
    assert_eq!(easing("2026-11-10T23:59:59Z", first_hour), "just after midnight tonight");
    assert_eq!(easing("2026-11-11T00:10:00Z", first_hour), "between midnight and 1am today");
}

#[test]
fn the_day_the_clocks_go_forward() {
    // Sunday 29 March 2026: 00:59 GMT is followed by 02:00 BST.
    let saturday = "2026-03-28T12:00:00Z";
    assert_eq!(dry(saturday, "2026-03-29T00:30:00Z"), "about 12:30am tomorrow");
    assert_eq!(dry(saturday, "2026-03-29T01:00:00Z"), "about 2am tomorrow");
    assert_eq!(dry(saturday, "2026-03-29T14:00:00Z"), "about 3pm tomorrow");
    let window = span("2026-03-29T00:00:00Z", "2026-03-29T01:00:00Z");
    assert_eq!(stretch(saturday, window), "from midnight to 2am tomorrow");
    let whole_day = span("2026-03-29T00:00:00Z", "2026-03-29T23:00:00Z");
    assert_eq!(easing(saturday, whole_day), "tomorrow", "it is 23 hours long");
    assert_eq!(dry(saturday, "2026-03-29T23:00:00Z"), "midnight tomorrow night");
}

#[test]
fn the_day_the_clocks_go_back() {
    // Sunday 25 October 2026: 01:59 BST is followed by 01:00 GMT.
    let saturday = "2026-10-24T12:00:00Z";
    let repeated = span("2026-10-25T00:00:00Z", "2026-10-25T01:00:00Z");
    assert_eq!(stretch(saturday, repeated), "about 1am tomorrow", "never from 1am to 1am");
    let backwards = span("2026-10-25T00:30:00Z", "2026-10-25T01:10:00Z");
    assert_eq!(stretch(saturday, backwards), "about 1:30am tomorrow", "never from 1:30 to 1:10am");
    let after = span("2026-10-25T01:00:00Z", "2026-10-25T03:00:00Z");
    assert_eq!(stretch(saturday, after), "from 1 to 3am tomorrow");
    let whole_day = span("2026-10-24T23:00:00Z", "2026-10-26T00:00:00Z");
    assert_eq!(easing(saturday, whole_day), "tomorrow", "it is 25 hours long");
    let driest = plain(saturday, Say::DriestHour { window: repeated, chance: pct(10) });
    // Not "the driest hour": three times in four another hour that day is just as dry.
    assert_eq!(driest, "It is as dry as it gets about 1am tomorrow, with a 10% chance of rain.");
}

#[test]
fn the_year_ends() {
    let new_years_eve = "2026-12-31T16:00:00Z"; // a Thursday
    assert_eq!(dry(new_years_eve, "2027-01-01T00:00:00Z"), "midnight tonight");
    assert_eq!(dry(new_years_eve, "2027-01-01T15:00:00Z"), "about 3pm tomorrow");
    assert_eq!(dry(new_years_eve, "2027-01-02T15:00:00Z"), "about 3pm on Saturday");
    assert_eq!(dry(new_years_eve, "2027-01-08T15:00:00Z"), "about 3pm on 8 January");
    let window = span("2026-12-31T22:00:00Z", "2027-01-01T02:00:00Z");
    assert_eq!(stretch(new_years_eve, window), "from 10pm tonight to 2am tomorrow");
    assert_eq!(dry("2027-01-01T09:00:00Z", "2026-12-31T15:00:00Z"), "about 3pm yesterday");
    // 29 February 2028 is a Tuesday.
    assert_eq!(dry("2028-02-28T09:00:00Z", "2028-02-29T15:00:00Z"), "about 3pm tomorrow");
    assert_eq!(dry("2028-02-28T09:00:00Z", "2028-03-01T15:00:00Z"), "about 3pm on Wednesday");
}

#[test]
fn ranges_of_dates() {
    let returns = |from: &str, to: &str| {
        let text = plain(TUESDAY, Say::SunReturns { earliest: utc(from), latest: utc(to) });
        let dates = text.strip_prefix("Direct sun should come back to this spot ").unwrap();
        dates.strip_suffix('.').unwrap().to_owned()
    };
    let noon = |date: &str| format!("{date}T12:00:00Z");
    for (from, to, words) in [
        ("2027-02-03", "2027-02-09", "between 3 and 9 February"),
        ("2027-01-28", "2027-02-03", "between 28 January and 3 February"),
        ("2026-12-28", "2027-01-03", "between 28 December and 3 January"),
        ("2027-02-05", "2027-02-05", "on 5 February"),
        ("2026-11-11", "2026-11-11", "tomorrow"),
        ("2026-11-09", "2026-11-12", "between 9 and 12 November"),
        ("2027-11-09", "2027-11-09", "on 9 November"),
        ("2027-11-10", "2027-11-10", "on 10 November 2027"),
        ("2027-11-10", "2027-11-12", "between 10 and 12 November 2027"),
    ] {
        assert_eq!(returns(&noon(from), &noon(to)), words);
    }
}

#[test]
fn a_backwards_stretch_is_still_a_sentence() {
    let backwards = span("2026-11-10T15:00:00Z", "2026-11-10T14:00:00Z");
    assert_eq!(stretch(TUESDAY, backwards), "about 3pm today");
    let empty = span("2026-11-11T00:00:00Z", "2026-11-11T00:00:00Z");
    assert_eq!(stretch(TUESDAY, empty), "at midnight tonight");
}
