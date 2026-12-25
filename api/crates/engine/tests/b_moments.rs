//! Watching a moment: counting versions, settling, flipping, the last word and when to look again.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "helpers outside #[test] functions, which clippy.toml does not exempt"
)]

mod b_common;

use b_common::{Uk, at_greenwich, between, greenwich, near, t, versions};
use proptest::prelude::*;
use sl_core::{
    Between, Input, LocalClock, NearForecast, RainOdds, Say, Source, UnixTime, Versions, WindowOdds,
    time::{DAY, HOUR, MINUTE},
};
use sl_engine::{
    Scene,
    moments::{Evidence, Look, MomentState, NoticeKind, Progress, SkyStep, describe, describe_notice, look},
};
use sl_testkit::testland_source;

use SkyStep::{Damp, Dry, Washout, Wet};

/// A barbecue in Greenwich Park, 14:00 to 18:00 on Saturday 9 January 2027. The last word is due at 8 that morning.
fn barbecue() -> Between {
    between("2027-01-09", "14:00", "18:00")
}

/// Hourly versions of the barbecue, so many dry out of so many, made at `issued_at`.
fn votes(dry: usize, of: usize, issued_at: UnixTime) -> Versions {
    let row = |n| if n < dry { vec![Some(0.0); 4] } else { vec![Some(0.0), Some(1.0), Some(0.3), Some(0.0)] };
    Versions { issued_at, ..versions("2027-01-09T14:00:00Z", 1, (0..of).map(row).collect()) }
}

/// A published chance of rain for the whole barbecue.
fn published(rain: f32, issued_at: UnixTime) -> NearForecast {
    let odds = RainOdds::new(4, vec![(0.2, rain)]).unwrap();
    let windows = vec![WindowOdds { window: barbecue(), odds, issued_at }];
    NearForecast { issued_at, windows, ..near(Vec::new()) }
}

/// Watches the barbecue, one look at a time.
struct Watch {
    progress: Progress,
    next: UnixTime,
}

impl Watch {
    fn new() -> Self {
        Self { progress: Progress::default(), next: UnixTime(0) }
    }

    fn look(&mut self, now: UnixTime, evidence: Evidence<'_>) -> &Look {
        let scene = Scene { cell: greenwich(), now, clock: &Uk };
        // As the API does, through text.
        let stored = serde_json::to_string(&self.progress).unwrap();
        let before = serde_json::from_str(&stored).unwrap();
        (self.progress, self.next) = look(scene, barbecue(), before, evidence);
        self.progress.looks.last().unwrap()
    }

    /// A look at a new run, in which so many of 18 stay dry.
    fn see(&mut self, now: &str, dry: usize) -> Vec<NoticeKind> {
        self.see_run(now, now, dry)
    }

    fn see_run(&mut self, now: &str, run: &str, dry: usize) -> Vec<NoticeKind> {
        let had = self.progress.notices.len();
        let versions = votes(dry, 18, t(run));
        self.look(t(now), Evidence { versions: Some(&versions), ..Evidence::default() });
        self.progress.notices[had..].iter().map(|n| n.kind).collect()
    }

    fn says(&self) -> Vec<Say> {
        let now = self.progress.looks.last().unwrap().at;
        describe(Scene { cell: greenwich(), now, clock: &Uk }, barbecue(), &self.progress)
    }
}

/// One look at some versions of a window.
fn count(versions: &Versions, window: Between) -> Look {
    let scene = at_greenwich("2027-01-08T00:00:00Z");
    let evidence = Evidence { versions: Some(versions), ..Evidence::default() };
    look(scene, window, Progress::default(), evidence).0.looks.pop().unwrap()
}

#[test]
fn hourly_rain_is_sorted_into_the_met_offices_classes() {
    // Slight up to 0.5 mm/h, moderate up to 4, heavy above (Fact Sheet 3), and rain from 0.2 (docs/design.md).
    let one = |mm| vec![Some(0.0), Some(mm), Some(0.0), Some(0.0)];
    let rows = [0.0, 0.19, 0.2, 0.49, 0.5, 3.9, 4.0, 30.0].map(one).to_vec();
    let found = count(&versions("2027-01-09T14:00:00Z", 1, rows), barbecue());
    let steps: Vec<SkyStep> = found.skies.iter().map(|sky| sky[1]).collect();
    assert_eq!(steps, [Washout, Washout, Wet, Wet, Damp, Damp, Dry, Dry]);
    assert_eq!((found.dry_versions, found.step_h), (2, 1));
}

#[test]
fn skies_run_from_grim_to_glorious() {
    let rows = [
        // Dry, though these four traces add up to more than the drizzle.
        vec![Some(0.15); 4],
        vec![Some(0.0), Some(0.25), Some(0.0), Some(0.0)],
        vec![Some(0.0); 4],
        vec![Some(1.0); 4],
        vec![Some(0.0), Some(6.0), Some(0.0), Some(0.0)],
    ];
    let found = count(&versions("2027-01-09T14:00:00Z", 1, rows.to_vec()), barbecue());
    let expected =
        [vec![Dry, Washout, Dry, Dry], vec![Wet; 4], vec![Dry, Damp, Dry, Dry], vec![Dry; 4], vec![Dry; 4]];
    assert_eq!((found.skies, found.dry_versions), (expected.to_vec(), 2));
}

#[test]
fn a_version_with_a_hole_is_not_counted_even_if_it_is_wet() {
    let rows = vec![
        vec![Some(0.0); 4],
        vec![Some(5.0), None, Some(0.0), Some(0.0)],
        vec![Some(0.0), None, Some(0.0), Some(0.0)],
        vec![Some(5.0), Some(0.0), Some(f32::NAN), Some(0.0)],
        vec![Some(0.0); 3],
    ];
    let found = count(&versions("2027-01-09T14:00:00Z", 1, rows.clone()), barbecue());
    assert_eq!((found.skies.len(), found.dry_versions), (1, 1));
    // With nothing whole there is nothing to count, and so no chance either.
    let none = count(&versions("2027-01-09T14:00:00Z", 1, rows[1..].to_vec()), barbecue());
    assert_eq!((none.skies.len(), none.covers, none.dry), (0, None, None));
}

#[test]
fn long_steps_are_counted_whole_and_say_so() {
    // Steps from midnight. The barbecue touches the third, 12 to 18.
    let step = |third| vec![Some(9.0), Some(9.0), third, Some(9.0)];
    let rows = vec![step(Some(0.4)), step(Some(0.5)), step(Some(1.2)), step(Some(9.8)), step(None)];
    let six_hourly = versions("2027-01-09T00:00:00Z", 6, rows);
    let found = count(&six_hourly, barbecue());
    // 0.5 mm is the spec's rain in six hours, and the other two limits grow alike: 0.5 and 4 times the root of 6.
    assert_eq!(found.skies, [[Washout], [Wet], [Damp], [Dry]]);
    let covers = between("2027-01-09", "12:00", "18:00");
    assert_eq!((found.covers, found.step_h, found.dry_versions), (Some(covers), 6, 1));

    // A minute longer, and it touches the next step too.
    let longer = Between::new(barbecue().from, barbecue().to.plus(MINUTE));
    let found = count(&six_hourly, longer);
    let covers = Between::new(covers.from, covers.to.plus(6 * HOUR));
    assert_eq!((found.covers, found.dry_versions, found.skies[0].len()), (Some(covers), 0, 2));
}

#[test]
fn a_longer_stretch_than_the_moment_is_always_named() {
    let covers = between("2027-01-09", "12:00", "18:00");
    let mut watch = Watch::new();
    let mut says = |now: &str, dry| {
        let row = |n| vec![Some(0.0), Some(0.0), Some(if n < dry { 0.0 } else { 2.0 }), Some(0.0)];
        let rows = (0..18).map(row).collect();
        let versions = Versions { issued_at: t(now), ..versions("2027-01-09T00:00:00Z", 6, rows) };
        watch.look(t(now), Evidence { versions: Some(&versions), ..Evidence::default() });
        watch.says()
    };
    let count = |dry| Say::MomentCount { dry, of: 18, covers };
    assert_eq!(says("2027-01-02T00:00:00Z", 13), [count(13)]);
    assert_eq!(says("2027-01-03T00:00:00Z", 9), [Say::MomentTossUp { dry_versions: 9, of: 18 }, count(9)]);
    says("2027-01-04T00:00:00Z", 18);
    says("2027-01-05T00:00:00Z", 18);
    let settled = Say::MomentSettled { dry: true, dry_versions: 18, of: 18 };
    assert_eq!(says("2027-01-06T00:00:00Z", 18), [settled, count(18)]);
}

#[test]
fn versions_that_cover_only_part_of_the_moment_do_not_count() {
    // Three hours are too few. Of ten, the first ones are missing.
    let rows = |from: &str| vec![vec![Some(0.0); if from.contains("T14:00") { 3 } else { 10 }]; 18];
    for from in ["2027-01-09T14:00:00Z", "2027-01-09T15:00:00Z", "2027-01-09T14:30:00Z"] {
        assert_eq!(count(&versions(from, 1, rows(from)), barbecue()).dry, None, "{from}");
    }
    let mut broken = votes(18, 18, t("2027-01-08T00:00:00Z"));
    broken.step_h = 0;
    assert_eq!(count(&broken, barbecue()).dry, None);
}

#[test]
fn a_count_is_pulled_towards_the_middle_and_more_so_when_it_is_small() {
    // Laplace's rule of succession: (dry + 1) / (all + 2).
    for (dry, of, percent) in [(18, 18, 95), (13, 18, 70), (0, 18, 5), (3, 3, 80), (1, 1, 65), (50, 50, 95)] {
        let found = count(&votes(dry, of, t("2027-01-08T00:00:00Z")), barbecue());
        assert_eq!(found.dry.unwrap().percent(), percent, "{dry} of {of}");
    }
}

#[test]
fn a_published_chance_for_the_very_window_wins() {
    let (run, other_run) = (t("2027-01-08T00:00:00Z"), t("2027-01-07T21:00:00Z"));
    let versions = votes(9, 18, other_run);
    let chance = |near: &NearForecast| {
        let evidence = Evidence { near: Some(near), versions: Some(&versions), missing: &[] };
        let found = Watch::new().look(run, evidence).clone();
        (found.dry.unwrap().percent(), found.issued_at, found.dry_versions)
    };
    // The count is still shown, with the time of its own run.
    assert_eq!(chance(&published(0.2, run)), (80, Some(other_run), 9));

    // Newer hours do not make an older window new, or three looks at one run could settle a moment.
    let newer_hours = NearForecast { issued_at: run.plus(2 * HOUR), ..published(0.2, run) };
    let evidence = Evidence { near: Some(&newer_hours), ..Evidence::default() };
    let mut watch = Watch::new();
    assert_eq!(watch.look(run.plus(3 * HOUR), evidence).odds_at, Some(run));
    let dry = 80.try_into().unwrap();
    assert_eq!(watch.says(), [Say::MomentChance { dry }, Say::MomentCollecting]);

    let mut wrong_window = published(0.2, run);
    wrong_window.windows[0].window.to = barbecue().to.plus(HOUR);
    let raw_model = NearForecast { calibrated: false, ..published(0.2, run) };
    let mut half_the_time = published(0.2, run);
    half_the_time.windows[0].odds = RainOdds::new(2, vec![(0.2, 0.2)]).unwrap();
    for near in [wrong_window, raw_model, half_the_time] {
        assert_eq!(chance(&near).0, 50, "{near:?}");
    }
}

/// Four hours at 20% are not a 41% chance of staying dry, because showers come in runs.
#[test]
fn hourly_chances_are_never_made_into_one() {
    let hours = b_common::hours_from("2027-01-09T14:00:00Z", 4, |h| sl_core::Hour {
        rain: RainOdds::new(1, vec![(0.2, 0.2)]),
        ..h
    });
    let near = near(hours);
    let mut watch = Watch::new();
    let found = watch.look(t("2027-01-08T00:00:00Z"), Evidence { near: Some(&near), ..Evidence::default() });
    assert_eq!((found.dry, found.sources.len()), (None, 0));
    assert_eq!(watch.says(), [Say::MomentCollecting]);
}

#[test]
fn a_look_keeps_what_it_was_given() {
    let run = t("2027-01-07T21:00:00Z");
    let versions = votes(13, 18, run);
    let other = Source { id: "other".into(), ..testland_source() };
    let near = NearForecast { sources: vec![other.clone()], ..published(0.3, run) };
    let missing = [Input::Radar];
    let mut watch = Watch::new();
    let evidence = Evidence { near: Some(&near), versions: Some(&versions), missing: &missing };
    let found = watch.look(t("2027-01-08T00:00:00Z"), evidence);
    assert_eq!((found.issued_at, found.covers), (Some(run), Some(barbecue())));
    assert_eq!((&found.missing[..], &found.sources), (&missing[..], &vec![other, testland_source()]));
    // Not credited when it was not used.
    let elsewhere = NearForecast { windows: Vec::new(), ..near };
    let evidence = Evidence { near: Some(&elsewhere), versions: Some(&versions), missing: &[] };
    assert_eq!(watch.look(t("2027-01-08T03:00:00Z"), evidence).sources, [testland_source()]);
}

const SETTLED: [NoticeKind; 1] = [NoticeKind::Settled];
const FLIPPED: [NoticeKind; 1] = [NoticeKind::Flipped];
const FINAL: [NoticeKind; 1] = [NoticeKind::Final];

#[test]
fn it_settles_on_the_third_look_that_is_nearly_sure() {
    // 17 of 18 is 18/20, which is 90%.
    let mut watch = Watch::new();
    assert_eq!(watch.see("2027-01-05T00:00:00Z", 17), []);
    assert_eq!(watch.see("2027-01-05T06:00:00Z", 18), []);
    assert_eq!(watch.progress.looks.last().unwrap().state, MomentState::Watching);
    assert_eq!(watch.see("2027-01-05T12:00:00Z", 17), SETTLED);
    assert_eq!(watch.progress.looks.last().unwrap().state, MomentState::Settled);
    let notice = watch.progress.notices[0];
    assert_eq!((notice.dry.percent(), notice.dry_versions, notice.of), (90, 17, 18));
    assert_eq!(watch.says(), [Say::MomentSettled { dry: true, dry_versions: 17, of: 18 }]);
    // Once is enough.
    assert_eq!(watch.see("2027-01-05T18:00:00Z", 18), []);
}

#[test]
fn it_settles_on_rain_as_well() {
    let mut watch = Watch::new();
    watch.see("2027-01-05T00:00:00Z", 1);
    watch.see("2027-01-05T06:00:00Z", 0);
    assert_eq!(watch.see("2027-01-05T12:00:00Z", 1), SETTLED);
    assert_eq!(watch.says(), [Say::MomentSettled { dry: false, dry_versions: 1, of: 18 }]);
}

#[test]
fn it_does_not_settle_on_less() {
    let seen = |looks: [(&str, usize); 3]| {
        let mut watch = Watch::new();
        looks.map(|(now, dry)| watch.see(now, dry)).concat()
    };
    let (a, b, c) = ("2027-01-05T00:00:00Z", "2027-01-05T03:00:00Z", "2027-01-05T06:00:00Z");
    assert_eq!(seen([(a, 18), (b, 18), (c, 18)]), SETTLED);
    // 16 of 18 is 85%.
    assert_eq!(seen([(a, 16), (b, 18), (c, 18)]), []);
    assert_eq!(seen([(a, 18), (b, 18), (c, 16)]), []);
    assert_eq!(seen([(a, 0), (b, 18), (c, 18)]), [], "sure of opposite things");
    assert_eq!(seen([(a, 18), (b, 18), ("2027-01-05T05:59:59Z", 18)]), [], "too close together");
}

/// 88% reads as 90%, but the rule is about the chance and not about how it is shown.
#[test]
fn rounding_does_not_settle_anything() {
    for (rain, percent, settles) in [(0.12, 90, false), (0.1, 90, true), (0.9, 10, true), (0.88, 10, false)] {
        let mut watch = Watch::new();
        for now in ["2027-01-08T00:00:00Z", "2027-01-08T03:00:00Z", "2027-01-08T06:00:00Z"].map(t) {
            let near = published(rain, now);
            let found = watch.look(now, Evidence { near: Some(&near), ..Evidence::default() });
            assert_eq!(found.dry.unwrap().percent(), percent);
        }
        assert_eq!(watch.progress.settled_dry.is_some(), settles, "{rain}");
    }
}

#[test]
fn a_run_seen_twice_counts_once() {
    let mut watch = Watch::new();
    let run = "2027-01-05T00:00:00Z";
    for now in ["2027-01-05T00:00:00Z", "2027-01-05T06:00:00Z", "2027-01-05T12:00:00Z"] {
        assert_eq!(watch.see_run(now, run, 18), []);
    }
    assert_eq!(watch.progress.looks.len(), 1);
    watch.see("2027-01-05T18:00:00Z", 18);
    assert_eq!(watch.see("2027-01-06T00:00:00Z", 18), SETTLED);
}

/// The run that counts is the one behind the chance. New versions beside an old published chance add nothing.
#[test]
fn an_old_chance_beside_new_versions_counts_once() {
    let settles = |new_chance: bool| {
        let mut watch = Watch::new();
        for now in ["2027-01-08T00:00:00Z", "2027-01-08T03:00:00Z", "2027-01-08T06:00:00Z"].map(t) {
            let first = t("2027-01-08T00:00:00Z");
            let (odds_run, versions_run) = if new_chance { (now, first) } else { (first, now) };
            let (near, versions) = (published(0.05, odds_run), votes(18, 18, versions_run));
            watch.look(now, Evidence { near: Some(&near), versions: Some(&versions), missing: &[] });
        }
        watch.progress.settled_dry.is_some()
    };
    assert_eq!((settles(true), settles(false)), (true, false));
}

#[test]
fn hourly_looks_settle_no_sooner_than_slow_ones() {
    let mut watch = Watch::new();
    let start = t("2027-01-05T00:00:00Z");
    for hour in 0..24 {
        let now = start.plus(hour * HOUR).rfc3339();
        assert_eq!(watch.see(&now, 18), if hour == 6 { SETTLED.to_vec() } else { vec![] }, "hour {hour}");
        assert!(watch.progress.looks.len() <= 7);
    }
}

/// Settled on dry, at three-hourly looks up to noon on the 7th.
fn settled() -> Watch {
    let mut watch = Watch::new();
    watch.see("2027-01-07T06:00:00Z", 18);
    watch.see("2027-01-07T09:00:00Z", 18);
    assert_eq!(watch.see("2027-01-07T12:00:00Z", 18), SETTLED);
    watch
}

#[test]
fn it_flips_on_the_third_run_in_a_row_on_the_other_side() {
    let mut watch = settled();
    assert_eq!(watch.see("2027-01-07T15:00:00Z", 6), []);
    assert_eq!(watch.see("2027-01-07T18:00:00Z", 0), []);
    // Not a change of mind yet, but it does not repeat that it will be dry. "Settled" beside a 5% chance of staying dry
    // would read as settled on rain.
    assert_eq!(watch.progress.settled_dry, Some(true));
    assert_eq!(watch.progress.looks.last().unwrap().state, MomentState::Watching);
    assert_eq!(watch.says(), [Say::MomentCount { dry: 0, of: 18, covers: barbecue() }]);
    assert_eq!(watch.see("2027-01-07T21:00:00Z", 6), FLIPPED);
    assert_eq!(watch.says(), [Say::MomentFlipped { dry: false, dry_versions: 6, of: 18 }]);
    assert_eq!(watch.progress.looks.last().unwrap().state, MomentState::Watching);

    // The next look says how things are, and not that they changed.
    assert_eq!(watch.see("2027-01-07T22:00:00Z", 3), []);
    assert_eq!(watch.says(), [Say::MomentCount { dry: 3, of: 18, covers: barbecue() }]);

    // It can settle again, but a phone hears of each kind of news once.
    let more =
        ["2027-01-08T00:00:00Z", "2027-01-08T03:00:00Z", "2027-01-08T06:00:00Z"].map(|now| watch.see(now, 0));
    assert_eq!(more.concat(), []);
    assert_eq!(watch.progress.settled_dry, Some(false));
}

#[test]
fn it_does_not_flip_on_less() {
    let after = |looks: [usize; 3]| {
        let mut watch = settled();
        let times = ["2027-01-07T15:00:00Z", "2027-01-07T18:00:00Z", "2027-01-07T21:00:00Z"];
        std::iter::zip(times, looks).flat_map(|(now, dry)| watch.see(now, dry)).collect::<Vec<_>>()
    };
    assert_eq!(after([6, 6, 6]), FLIPPED);
    assert_eq!(after([6, 12, 6]), [], "back for one run");
    assert_eq!(after([6, 9, 6]), [], "50% is on neither side");
    assert_eq!(after([12, 6, 6]), []);
    let mut wet = Watch::new();
    let times = ["2027-01-07T00:00:00Z", "2027-01-07T03:00:00Z", "2027-01-07T06:00:00Z"];
    assert_eq!(times.map(|now| wet.see(now, 0)).concat(), SETTLED);
    // The same again without versions, whose count would have a say in it.
    for (now, rain) in
        [("2027-01-07T09:00:00Z", 0.3), ("2027-01-07T12:00:00Z", 0.3), ("2027-01-07T15:00:00Z", 0.5)]
    {
        let near = published(rain, t(now));
        wet.look(t(now), Evidence { near: Some(&near), ..Evidence::default() });
    }
    assert_eq!(wet.progress.settled_dry, Some(false));
    // The same run three times is one run.
    let mut watch = settled();
    for now in ["2027-01-07T15:00:00Z", "2027-01-07T18:00:00Z", "2027-01-07T21:00:00Z"] {
        assert_eq!(watch.see_run(now, "2027-01-07T15:00:00Z", 0), []);
    }
}

#[test]
fn a_flip_needs_something_settled() {
    let mut watch = Watch::new();
    let start = t("2027-01-07T00:00:00Z");
    for (n, dry) in [13, 13, 13, 5, 5, 5, 13, 13, 13].into_iter().enumerate() {
        assert_eq!(watch.see(&start.plus(n as i64 * 3 * HOUR).rfc3339(), dry), [], "look {n}");
    }
}

#[test]
fn a_published_chance_that_the_versions_deny_is_no_news() {
    let mut watch = Watch::new();
    for now in ["2027-01-08T00:00:00Z", "2027-01-08T03:00:00Z", "2027-01-08T06:00:00Z"].map(t) {
        let (near, versions) = (published(0.05, now), votes(4, 18, now));
        watch.look(now, Evidence { near: Some(&near), versions: Some(&versions), missing: &[] });
    }
    assert_eq!((watch.progress.settled_dry, watch.progress.notices.len()), (None, 0));
}

#[test]
fn the_last_word_comes_six_hours_before() {
    let mut watch = Watch::new();
    watch.see("2027-01-09T02:00:00Z", 11);
    assert_eq!(watch.next, t("2027-01-09T05:00:00Z"));
    assert_eq!(watch.see("2027-01-09T05:00:00Z", 11), []);
    assert_eq!(watch.next, t("2027-01-09T08:00:00Z"));
    assert_eq!(watch.see("2027-01-09T07:59:59Z", 11), []);
    assert_eq!(watch.see("2027-01-09T08:00:00Z", 13), FINAL);
    let Say::MomentFinal { dry } = describe_notice(&watch.progress.notices[0]) else { panic!() };
    assert_eq!(dry.percent(), 70);
    // And it is the last.
    assert_eq!(watch.see("2027-01-09T11:00:00Z", 0), []);

    // Without room for two more looks it skips one, so as to be on time.
    let mut watch = Watch::new();
    watch.see("2027-01-09T02:00:01Z", 11);
    assert_eq!(watch.next, t("2027-01-09T08:00:00Z"));
}

#[test]
fn the_last_word_waits_for_a_look_that_knows_something() {
    let mut watch = Watch::new();
    watch.see("2027-01-09T05:00:00Z", 11);
    watch.look(t("2027-01-09T08:00:00Z"), Evidence::default());
    assert!(watch.progress.notices.is_empty());
    assert_eq!(watch.next, t("2027-01-09T09:00:00Z"));
    assert_eq!(watch.see("2027-01-09T09:00:00Z", 11), FINAL);
}

/// With nothing to count, the published chance is all there is to say.
#[test]
fn the_last_word_can_do_without_versions() {
    let mut watch = Watch::new();
    for now in ["2027-01-09T05:00:00Z", "2027-01-09T08:00:00Z"].map(t) {
        let near = published(0.3, now);
        watch.look(now, Evidence { near: Some(&near), ..Evidence::default() });
    }
    let notice = watch.progress.notices[0];
    assert_eq!((notice.kind, notice.dry.percent(), notice.of), (NoticeKind::Final, 70, 0));
    let last_word = Say::MomentFinal { dry: notice.dry };
    assert_eq!(watch.says(), [last_word, Say::MomentCollecting]);
}

/// Whoever adds a moment is looking at the answer.
#[test]
fn the_first_look_is_no_news() {
    let mut watch = Watch::new();
    assert_eq!(watch.see("2027-01-09T09:00:00Z", 18), []);
    assert_eq!(watch.see("2027-01-09T12:00:00Z", 18), FINAL);
}

#[test]
fn a_flip_at_the_last_moment_comes_before_the_last_word() {
    let mut watch = Watch::new();
    for (hour, dry) in [(8, 18), (11, 18), (14, 18), (17, 5), (20, 5)] {
        watch.see(&format!("2027-01-08T{hour:02}:00:00Z"), dry);
    }
    assert_eq!(watch.see("2027-01-09T08:00:00Z", 5), FLIPPED);
    assert_eq!(watch.see("2027-01-09T11:00:00Z", 5), FINAL);
}

/// Six hours before breakfast is the middle of the night.
#[test]
fn for_a_morning_the_last_word_comes_the_evening_before() {
    let due = |from: &str| {
        let from = t(from);
        let window = Between::new(from, from.plus(2 * HOUR));
        // Close enough to be looked at every three hours, so the last word is what cuts a wait short.
        let mut now = from.plus(-40 * HOUR);
        let mut progress = Progress::default();
        while progress.notices.is_empty() && now < from {
            let versions =
                Versions { issued_at: now, ..versions(&from.rfc3339(), 1, vec![vec![Some(0.0); 2]; 3]) };
            let scene = Scene { cell: greenwich(), now, clock: &Uk };
            let evidence = Evidence { versions: Some(&versions), ..Evidence::default() };
            (progress, now) = look(scene, window, progress, evidence);
        }
        progress.notices[0].at.rfc3339()
    };
    assert_eq!(due("2027-01-09T09:00:00Z"), "2027-01-08T20:00:00Z");
    assert_eq!(due("2027-01-09T04:00:00Z"), "2027-01-08T20:00:00Z");
    assert_eq!(due("2027-01-09T14:00:00Z"), "2027-01-09T08:00:00Z");
    // In summer time, where 8 in the evening is 19:00 UTC.
    assert_eq!(due("2027-07-10T08:00:00Z"), "2027-07-09T19:00:00Z");
    // On both days that the clocks change.
    assert_eq!(due("2027-10-31T13:00:00Z"), "2027-10-30T19:00:00Z");
    assert_eq!(due("2027-03-28T08:00:00Z"), "2027-03-27T20:00:00Z");
}

#[test]
fn the_next_look_comes_sooner_as_the_moment_nears() {
    let wait = |now: &str| {
        let mut watch = Watch::new();
        watch.see(now, 11);
        watch.next.since(t(now)) / HOUR
    };
    assert_eq!(wait("2027-01-02T00:00:00Z"), 24);
    assert_eq!(wait("2027-01-04T13:00:00Z"), 24);
    assert_eq!(wait("2027-01-04T14:00:00Z"), 6);
    assert_eq!(wait("2027-01-07T14:00:00Z"), 3);
    assert_eq!(wait("2027-01-09T10:00:00Z"), 3);
    // After the start there is nothing to add, so the next time is the end.
    assert_eq!(wait("2027-01-09T11:00:00Z"), 7);
}

/// Somebody is looking at the screen, and collecting the versions takes a few minutes.
#[test]
fn a_new_moment_is_looked_at_again_as_soon_as_its_versions_can_be_here() {
    let now = t("2027-01-08T00:00:00Z");
    let near = published(0.2, now);
    let looks = |missing: &[Input]| {
        let mut watch = Watch::new();
        let evidence = Evidence { near: Some(&near), missing, ..Evidence::default() };
        [now, now.plus(10 * MINUTE)].map(|at| {
            watch.look(at, evidence);
            watch.next.since(at) / MINUTE
        })
    };
    assert_eq!(looks(&[]), [10, 180], "only once, or a source that never answers is asked all day");
    assert_eq!(looks(&[Input::Versions]), [180, 180], "a source that failed is not on its way");

    // The same when a moment comes within reach.
    let mut watch = Watch::new();
    watch.look(t("2026-12-26T09:00:00Z"), Evidence::default());
    watch.look(t("2026-12-26T18:00:00Z"), Evidence::default());
    assert_eq!(watch.next, t("2026-12-26T18:10:00Z"));
}

#[test]
fn a_moment_beyond_every_ensemble_gets_a_day_and_not_a_guess() {
    let mut watch = Watch::new();
    let found = watch.look(t("2026-12-24T12:00:00Z"), Evidence::default());
    let answer_from = t("2026-12-26T18:00:00Z");
    assert_eq!((found.state, found.dry), (MomentState::TooFar, None));
    assert_eq!(watch.says(), [Say::MomentTooFar { answer_from }]);
    assert_eq!(watch.next, t("2026-12-25T12:00:00Z"));
    watch.look(t("2026-12-26T09:00:00Z"), Evidence::default());
    assert_eq!(watch.next, answer_from);
    // In range, and still nothing: that is a fault, not distance.
    let missing = [Input::Rain, Input::Versions];
    let found = watch.look(answer_from, Evidence { missing: &missing, ..Evidence::default() });
    assert_eq!((found.state, found.answer_from), (MomentState::Watching, None));
    let both = [Say::Missing { input: Input::Versions }, Say::Missing { input: Input::Rain }];
    assert_eq!(watch.says(), both);
    assert_eq!(watch.next, answer_from.plus(HOUR));
    // An ensemble that reaches further than expected is simply used.
    let mut early = Watch::new();
    early.see("2026-12-25T18:00:00Z", 9);
    assert_eq!(early.progress.looks[0].state, MomentState::Watching);
}

#[test]
fn nothing_changes_once_it_has_begun() {
    let mut watch = settled();
    let before = watch.progress.clone();
    assert_eq!(watch.see("2027-01-09T14:00:00Z", 0), []);
    assert_eq!((&watch.progress, watch.next), (&before, barbecue().to));
    watch.see("2027-01-09T18:00:00Z", 0);
    assert_eq!((&watch.progress, watch.next), (&before, t("2027-01-10T18:00:00Z")));
    let says = |now| describe(at_greenwich(now), barbecue(), &before);
    assert!(!says("2027-01-09T17:59:59Z").is_empty());
    assert_eq!(says("2027-01-09T18:00:00Z"), []);
    assert_eq!(describe(at_greenwich("2027-01-01T00:00:00Z"), barbecue(), &Progress::default()), []);
}

#[test]
fn a_toss_up_is_called_one() {
    let mut watch = Watch::new();
    watch.see("2027-01-05T00:00:00Z", 10);
    assert_eq!(watch.says(), [Say::MomentTossUp { dry_versions: 10, of: 18 }]);
    watch.see("2027-01-05T06:00:00Z", 13);
    assert_eq!(watch.says(), [Say::MomentCount { dry: 13, of: 18, covers: barbecue() }]);
    // Not when the published chance is even and the count next to it is not.
    let now = t("2027-01-08T00:00:00Z");
    let (near, versions) = (published(0.5, now), votes(16, 18, now));
    watch.look(now, Evidence { near: Some(&near), versions: Some(&versions), missing: &[] });
    assert_eq!(watch.says(), [Say::MomentCount { dry: 16, of: 18, covers: barbecue() }]);
}

#[test]
fn a_look_without_an_answer_keeps_what_was_settled_and_says_what_is_missing() {
    let mut watch = settled();
    let missing = [Input::Versions];
    let found = watch.look(t("2027-01-07T15:00:00Z"), Evidence { missing: &missing, ..Evidence::default() });
    assert_eq!((found.state, found.dry), (MomentState::Watching, None));
    assert_eq!(watch.says(), [Say::Missing { input: Input::Versions }]);
    // The next look goes on from before.
    assert_eq!(watch.see("2027-01-07T18:00:00Z", 13), []);
    assert_eq!(watch.progress.looks.last().unwrap().state, MomentState::Settled);
    // And between three runs in a row, one without an answer is no interruption.
    assert_eq!(watch.see("2027-01-07T21:00:00Z", 6), []);
    watch.look(t("2027-01-08T00:00:00Z"), Evidence::default());
    assert_eq!(watch.see("2027-01-08T03:00:00Z", 6), []);
    assert_eq!(watch.see("2027-01-08T06:00:00Z", 6), FLIPPED);
}

#[test]
fn progress_can_be_read_by_older_and_newer_versions() {
    // What the first version of this code would have stored, before some fields existed.
    let old = r#"{"looks":[{"at":1799971200,"state":"watching","dry":70,"skies":[],"step_h":1,"dry_versions":0,
        "answer_from":null,"sources":[],"from_the_future":1}],"moon":true}"#;
    let old: Progress = serde_json::from_str(old).unwrap();
    assert_eq!((old.looks.len(), old.notices.len(), old.settled_dry), (1, 0, None));
    assert_eq!(serde_json::from_str::<Progress>("{}").unwrap(), Progress::default());
    // And it goes on from there.
    let versions = votes(18, 18, t("2027-01-08T00:00:00Z"));
    let evidence = Evidence { versions: Some(&versions), ..Evidence::default() };
    let (new, _) = look(at_greenwich("2027-01-08T00:00:00Z"), barbecue(), old, evidence);
    assert_eq!(new.looks.len(), 2);
}

#[test]
fn progress_stays_small() {
    // The largest ensemble there is: 51 members, a day of hourly steps.
    let day = Between::new(t("2027-01-09T00:00:00Z"), t("2027-01-10T00:00:00Z"));
    let mut progress = Progress::default();
    for look_no in 0..12 {
        let now = t("2027-01-07T00:00:00Z").plus(look_no * 3 * HOUR);
        let wet = vec![vec![Some(5.0); 24]; 51];
        let versions = Versions { issued_at: now, ..versions("2027-01-09T00:00:00Z", 1, wet) };
        let scene = Scene { cell: greenwich(), now, clock: &Uk };
        let evidence = Evidence { versions: Some(&versions), ..Evidence::default() };
        (progress, _) = look(scene, day, progress, evidence);
    }
    assert_eq!((progress.looks.len(), progress.notices.len()), (3, 1));
    assert_eq!(progress.looks.iter().filter(|l| !l.skies.is_empty()).count(), 1, "only the newest is drawn");
    let bytes = serde_json::to_string(&progress).unwrap().len();
    assert!(bytes < 20_000, "{bytes}");
}

/// What one look can find: how long after the last, dry versions out of how many, a published chance of rain,
/// and whether the run is new.
type Step = (i64, usize, usize, Option<f32>, bool);

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let often_sure = prop_oneof![Just(0usize), Just(18), 0usize..=18];
    let step = (
        0i64..30_000,
        often_sure,
        prop_oneof![Just(18usize), 0usize..=18],
        any::<Option<bool>>(),
        0.0f32..=1.0,
    );
    let step =
        step.prop_map(|(gap, dry, of, near, rain)| (gap, dry.min(of), of, near.map(|_| rain), gap % 5 != 0));
    prop::collection::vec(step, 0..60)
}

proptest! {
    #[test]
    fn no_more_than_three_notices_and_none_against_its_own_look(steps in steps(), lead in 0i64..20) {
        let mut watch = Watch::new();
        let mut now = barbecue().from.plus(-lead * DAY / 2);
        let mut run = now;
        for (gap, dry, of, rain, new_run) in steps {
            now = now.plus(gap);
            if new_run {
                run = now;
            }
            let versions = votes(dry, of, run);
            let near = rain.map(|rain| published(rain, run));
            let had = watch.progress.notices.len();
            let scene = Scene { cell: greenwich(), now, clock: &Uk };
            let evidence = Evidence { near: near.as_ref(), versions: Some(&versions), missing: &[] };
            let (after, next) = look(scene, barbecue(), watch.progress.clone(), evidence);
            watch.progress = after;

            prop_assert!(next > now);
            prop_assert!(next.since(now) >= 10 * MINUTE || next == barbecue().to);
            let kinds: Vec<_> = watch.progress.notices.iter().map(|n| n.kind).collect();
            prop_assert!(kinds.len() <= 3);
            prop_assert!(kinds.iter().enumerate().all(|(n, kind)| !kinds[..n].contains(kind)), "{:?}", kinds);
            prop_assert!(kinds.iter().rev().skip(1).all(|kind| *kind != NoticeKind::Final), "{:?}", kinds);
            if kinds.len() == had {
                continue;
            }
            prop_assert_eq!(kinds.len(), had + 1);
            let found = watch.progress.looks.last().unwrap();
            let notice = watch.progress.notices.last().unwrap();
            prop_assert_eq!((notice.at, Some(notice.dry)), (now, found.dry));
            prop_assert_eq!((notice.dry_versions, notice.of as usize), (found.dry_versions, found.skies.len()));
            if let Say::MomentSettled { dry, .. } | Say::MomentFlipped { dry, .. } = describe_notice(notice) {
                prop_assert_eq!(dry, notice.dry.percent() > 50);
                let most_agree = if dry { found.dry_versions * 2 > notice.of } else { found.dry_versions * 2 < notice.of };
                prop_assert!(notice.of == 0 || most_agree);
            }
        }
    }

    #[test]
    fn any_evidence_is_survived(
        members in prop::collection::vec(prop::collection::vec(any::<Option<f32>>(), 0..12), 0..8),
        (step_h, period_h) in any::<(u8, u8)>(),
        times in prop::array::uniform8(prop_oneof![any::<i64>(), 0i64..200_000, Just(i64::MIN), Just(i64::MAX)]),
        calibrated in any::<bool>(),
        stored in any::<(bool, bool, bool)>(),
    ) {
        let [now, from, to, covers, run, near_from, near_to, old_at] = times.map(UnixTime);
        let window = Between::new(from, to);
        let versions = Versions {
            covers: Between::new(covers, covers.plus(HOUR)), issued_at: run, step_h, members,
            sources: Vec::new(),
        };
        let odds = RainOdds::new(period_h, vec![(0.2, 0.5)]).unwrap();
        let windows = vec![WindowOdds { window: Between::new(near_from, near_to), odds: odds.clone(), issued_at: run },
            WindowOdds { window, odds, issued_at: run }];
        let near = NearForecast { calibrated, windows, issued_at: run, ..near(Vec::new()) };
        let mut before = Progress { settled_dry: stored.0.then_some(stored.1), ..Progress::default() };
        if stored.2 {
            let mut old = count(&votes(3, 18, old_at), barbecue());
            old.at = old_at;
            before.looks = vec![old; 4];
        }
        let scene = Scene { cell: greenwich(), now, clock: &Utc };
        let evidence = Evidence { near: Some(&near), versions: Some(&versions), missing: &[Input::Rain] };
        let (after, _) = look(scene, window, before, evidence);
        describe(scene, window, &after);
    }
}

struct Utc;

impl LocalClock for Utc {
    fn offset_secs(&self, _: UnixTime) -> i64 {
        0
    }
}
