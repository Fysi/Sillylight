//! Marking our own homework.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "these are tests")]

mod a_shared;

use a_shared::{at, calm, no_warnings, scene};
use sl_core::{
    Between, Bucket, Check, DayTally, Probability, RainEvent, RainOdds, Receipts, Say, time::DAY, time::HOUR,
};
use sl_engine::{
    forecast::brief,
    receipts::{Bin, Marks, marks},
};

const NOW: &str = "2026-12-25T10:00:00Z";

/// A forecast for the daytime some days ago, issued the evening before.
fn check(days_ago: i64, said: f64, happened: Option<bool>) -> Check {
    let morning = at("2026-12-25T07:00:00Z").plus(-days_ago * DAY);
    Check {
        date: morning.date(),
        window: Between::new(morning, morning.plus(12 * HOUR)),
        issued_at: morning.plus(-12 * HOUR),
        event: RainEvent::over(12),
        said: Probability::new(said).unwrap(),
        happened,
        pending: false,
        truth: None,
        replayed: false,
    }
}

fn replayed(check: Check) -> Check {
    Check { replayed: true, ..check }
}

fn marked(here: Vec<Check>) -> Marks {
    marks(scene(NOW), &Receipts { here, region: Vec::new(), sources: Vec::new() })
}

fn miss(days_ago: i64, percent: u8, rained: bool) -> Option<Say> {
    let day = at("2026-12-25T07:00:00Z").plus(-days_ago * DAY);
    let (chance, event) = (percent.try_into().unwrap(), RainEvent::over(12));
    Some(Say::WorstMiss { day, chance, event, rained, replayed: false })
}

#[test]
fn the_worst_miss_is_the_call_furthest_from_what_happened() {
    let here = vec![
        check(1, 0.60, Some(false)),
        check(2, 0.10, Some(true)),
        check(3, 0.85, Some(false)),
        check(4, 0.95, Some(true)),
    ];
    assert_eq!(marked(here).worst_miss, miss(2, 10, true));
    let tie = vec![check(1, 0.90, Some(false)), check(2, 0.10, Some(true))];
    assert_eq!(marked(tie).worst_miss, miss(1, 90, false), "the newest of equals");
}

#[test]
fn a_replayed_miss_is_not_hidden() {
    let here = vec![check(1, 0.60, Some(false)), replayed(check(2, 0.95, Some(false)))];
    let Some(Say::WorstMiss { day, chance, event, rained, .. }) = miss(2, 95, false) else { panic!() };
    assert_eq!(marked(here).worst_miss, Some(Say::WorstMiss { day, chance, event, rained, replayed: true }));
}

/// The radar judges half a millimetre and a gauge 0.2 mm, so their chances are not of the same thing.
#[test]
fn a_miss_knows_which_rain_its_chance_was_of() {
    let half_a_millimetre = RainEvent { min_mm_e2: 50, period_h: 12 };
    let radar = |days_ago, said, rained| Check { event: half_a_millimetre, ..check(days_ago, said, rained) };
    let here = vec![check(1, 0.20, Some(true)), radar(2, 0.10, Some(true))];
    let Some(Say::WorstMiss { event, .. }) = marked(here).worst_miss else { panic!() };
    assert_eq!(event, half_a_millimetre);
}

#[test]
fn a_fortnight_without_a_miss_counts_the_days_that_were_scored() {
    let pending = Check { pending: true, happened: Some(false), ..check(0, 0.95, None) };
    let here = vec![
        pending,
        check(1, 0.90, Some(true)),
        Check { event: RainEvent::HOURLY, ..check(1, 0.10, Some(false)) },
        check(2, 0.90, None),
        check(3, 0.50, Some(true)),
        replayed(check(4, 0.10, Some(false))),
    ];
    assert_eq!(marked(here).worst_miss, Some(Say::NoMisses { days: 2 }));
    assert_eq!(marked(vec![check(1, 0.9, None)]).worst_miss, None, "nothing was scored");
    let only_replayed = vec![replayed(check(1, 0.9, Some(true)))];
    assert_eq!(marked(only_replayed).worst_miss, None, "a replay is no record of ours");
}

#[test]
fn only_the_last_fortnight_is_listed_newest_first() {
    let here =
        vec![check(15, 0.05, Some(true)), check(14, 0.3, None), check(0, 0.4, None), check(3, 0.5, None)];
    let marks = marked(here);
    let dates: Vec<&str> = marks.fortnight.iter().map(|check| check.date.as_str()).collect();
    assert_eq!(dates, ["2026-12-25", "2026-12-22", "2026-12-11"]);
    assert_eq!(marks.worst_miss, None, "15 days ago is no longer recent");
}

fn early(right: u32, of: u32, undecided: u32) -> Option<Say> {
    Some(Say::TooEarlyToScore { right, of, undecided })
}

#[test]
fn the_score_counts_firm_live_calls_that_are_settled() {
    let mut here = vec![
        check(1, 0.80, Some(true)),
        check(2, 0.20, Some(false)),
        check(3, 0.90, Some(false)),
        // Too vague, not in yet and not ours.
        check(4, 0.70, Some(true)),
        Check { pending: true, ..check(6, 0.9, Some(true)) },
        replayed(check(7, 0.9, Some(true))),
    ];
    assert_eq!(marked(here.clone()).score, early(2, 3, 0));
    // Four live days are scored so far. With five more it is still early, and with six it is not.
    here.extend((20..25).map(|n| check(n, 0.05, Some(false))));
    assert_eq!(marked(here.clone()).score, early(7, 8, 0));
    here.push(check(24, 0.95, Some(true)));
    assert_eq!(marked(here.clone()).score, early(8, 9, 0), "the same day twice");
    here.push(check(25, 0.05, Some(false)));
    assert_eq!(marked(here).score, Some(Say::Score { right: 9, of: 10, undecided: 0 }));
}

/// The radar cannot judge between 0.2 and 1 mm, and those are the hard days. Leaving them out in silence flatters us.
#[test]
fn firm_calls_that_nobody_could_judge_are_counted_beside_the_score() {
    let mut here = vec![
        check(1, 0.10, Some(false)),
        check(2, 0.20, None),
        check(3, 0.80, None),
        // Too vague, still waiting for the measurements and not ours.
        check(4, 0.25, None),
        check(5, 0.75, None),
        Check { pending: true, ..check(6, 0.9, None) },
        replayed(check(7, 0.9, None)),
    ];
    let marks = marked(here.clone());
    assert_eq!((marks.score, marks.undecided_calls), (early(1, 1, 2), 2));

    here.extend((8..=16).map(|n| check(n, 0.95, Some(true))));
    let marks = marked(here);
    assert_eq!(marks.score, Some(Say::Score { right: 10, of: 10, undecided: 2 }));

    let marks = marked(vec![check(1, 0.10, None), check(2, 0.5, Some(true))]);
    assert_eq!((marks.score, marks.undecided_calls), (None, 1), "nothing was judged, so there is no score");
}

#[test]
fn no_firm_calls_mean_no_score() {
    assert_eq!(marked(vec![check(1, 0.5, Some(true))]).score, None);
    assert_eq!(marked(vec![replayed(check(1, 0.9, Some(true)))]).score, None);
    assert_eq!(marked(Vec::new()), Marks::default());
}

/// 10 stations said `said` and it rained at `happened` of them.
fn tally(day: i64, event: RainEvent, replayed: bool, said: f64, happened: u32) -> DayTally {
    let mut buckets = [Bucket::default(); 10];
    let bucket =
        [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9].iter().rposition(|low| said >= *low).unwrap();
    buckets[bucket] = Bucket { said: 10, happened, sum: 10.0 * said };
    let (wet, dry) = (f64::from(happened), f64::from(10 - happened));
    DayTally {
        date: at("2026-10-01T00:00:00Z").plus(day * DAY).date(),
        replayed,
        event,
        buckets,
        squared_error: wet * (1.0 - said).powi(2) + dry * said * said,
        undecided: 1,
    }
}

fn region(region: Vec<DayTally>) -> Marks {
    marks(scene(NOW), &Receipts { here: Vec::new(), region, sources: Vec::new() })
}

#[test]
fn live_and_replayed_and_each_event_stand_apart() {
    let (hourly, day) = (RainEvent::HOURLY, RainEvent::over(12));
    let marks = region(vec![
        tally(0, day, true, 0.8, 8),
        tally(0, day, false, 0.8, 6),
        tally(1, day, false, 0.7, 7),
        tally(1, day, false, 0.1, 1),
        tally(1, hourly, false, 0.2, 2),
    ]);
    let shape: Vec<_> = marks.region.iter().map(|r| (r.replayed, r.event, r.days, r.bins.len())).collect();
    assert_eq!(shape, [(false, hourly, 1, 1), (false, day, 2, 3), (true, day, 1, 1)]);
    let ours = &marks.region[1];
    assert_eq!((marks.region[0].undecided, ours.undecided), (1, 3), "each of these days left one gauge out");
    assert_eq!(ours.bins[0], Bin { said: 0.1, happened: 1, of: 10 });
    assert_eq!(ours.bins[1], Bin { said: 0.7, happened: 7, of: 10 });
    assert_eq!(ours.bins[2], Bin { said: 0.8, happened: 6, of: 10 });
}

#[test]
fn a_bin_adds_up_its_days() {
    let event = RainEvent::over(12);
    let marks = region(vec![tally(0, event, false, 0.70, 6), tally(1, event, false, 0.76, 9)]);
    let bins = &marks.region[0].bins;
    assert_eq!((bins.len(), bins[0].happened, bins[0].of), (1, 15, 20));
    assert!((bins[0].said - 0.73).abs() < 1e-9, "{}", bins[0].said);
}

#[test]
fn skill_waits_for_30_different_days() {
    let event = RainEvent::over(12);
    // By hand: every other day 90% with 9 of 10 wet, and 10% with 1 of 10 wet. Half are wet, so always saying 50%
    // costs 0.25 a call. Ours cost 0.9 × 0.01 + 0.1 × 0.81 = 0.09. That removes 64% of the error.
    let days = |n: i64| {
        (0..n)
            .map(|day| if day % 2 == 0 { (0.9, 9) } else { (0.1, 1) })
            .zip(0..)
            .map(|((said, wet), day)| tally(day, event, false, said, wet))
            .collect::<Vec<_>>()
    };
    let thirty = &region(days(30)).region[0];
    assert_eq!(thirty.days, 30);
    assert!((thirty.skill.unwrap() - 0.64).abs() < 1e-9, "{:?}", thirty.skill);

    // 30 tallies from 28 days: more stations do not make more days.
    let mut twice = days(28);
    twice.extend(days(2));
    let twice = &region(twice).region[0];
    assert_eq!((twice.days, twice.skill), (28, None));
}

#[test]
fn skill_needs_both_kinds_of_day_and_can_be_worse_than_guessing() {
    let event = RainEvent::over(12);
    let always_wet = (0..30).map(|day| tally(day, event, false, 0.9, 10)).collect();
    assert_eq!(region(always_wet).region[0].skill, None, "the average is perfect, so nothing can beat it");
    let upside_down =
        (0..30).map(|day| tally(day, event, false, [0.9, 0.1][day as usize % 2], [1, 9][day as usize % 2]));
    // Said 0.9 and rained 1 time in 10, then said 0.1 and rained 9 times in 10: 0.73 against 0.25 for the average.
    let skill = region(upside_down.collect()).region[0].skill.unwrap();
    assert!((skill - (1.0 - 0.73 / 0.25)).abs() < 1e-9, "{skill}");
}

#[test]
fn a_tally_of_nothing_is_left_out() {
    let empty = DayTally { buckets: [Bucket::default(); 10], ..tally(0, RainEvent::HOURLY, false, 0.5, 0) };
    assert_eq!(region(vec![empty]).region, []);
}

// "When we say 70%", beside the headline.

/// The track record beside a headline whose chance is 72% for `event`.
fn track_record(region: Vec<DayTally>) -> Option<Say> {
    let mut near = calm(at(NOW));
    near.hours[4].rain = RainOdds::new(1, vec![(0.1, 0.72), (0.25, 0.72), (2.0, 0.0)]);
    let receipts = Receipts { here: Vec::new(), region, sources: Vec::new() };
    let brief = brief(scene(NOW), &near, &no_warnings(at(NOW)), sl_core::Mood::Plain, Some(&receipts));
    assert!(matches!(brief.headline, Say::RainLikely { .. }));
    brief.track_record
}

#[test]
fn a_track_record_is_about_calls_like_this_one() {
    let seventies =
        |n: i64| (0..n).map(|day| tally(day, RainEvent::HOURLY, false, 0.76, 7)).collect::<Vec<_>>();
    let mut region = seventies(30);
    region.push(tally(0, RainEvent::HOURLY, false, 0.95, 10));
    let chance = 75.try_into().unwrap();
    assert_eq!(track_record(region), Some(Say::TrackRecord { chance, happened: 210, of: 300 }));

    assert_eq!(track_record(seventies(29)), None, "too few days");
    let other = |event, replayed| (0..40).map(|day| tally(day, event, replayed, 0.76, 7)).collect();
    assert_eq!(track_record(other(RainEvent::over(12), false)), None, "another kind of rain");
    assert_eq!(track_record(other(RainEvent::HOURLY, true)), None, "a replay has no label in the sentence");
}
