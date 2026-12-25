//! Whatever the engine sends, the words are a sentence.
#![allow(clippy::indexing_slicing, clippy::unwrap_used)]

mod common;

use common::{INPUTS, KINDS, London, Material, kind, one_of_each, pct, utc, witty_at};
use proptest::prelude::*;
use sl_core::{
    Between, Chance, Input, LocalClock, Phrasebook, Say, UnixTime,
    time::{DAY, HOUR, MINUTE},
};
use sl_locale_en_gb::EnGb;

struct Offset(i64);

impl LocalClock for Offset {
    fn offset_secs(&self, _: UnixTime) -> i64 {
        self.0
    }
}

fn chances() -> impl Strategy<Value = Chance> {
    (1u8..=19).prop_map(|fives| pct(fives * 5))
}

/// Counts are usually small, and that is where the grammar changes.
fn counts() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..4, 0u32..60, any::<u32>()]
}

fn material(
    times: impl Strategy<Value = UnixTime>,
    stretches: impl Strategy<Value = Between>,
) -> impl Strategy<Value = Material> {
    // Infinities and NaN too.
    let float = proptest::num::f32::ANY;
    let numbers = (float, float, any::<i16>(), any::<i16>(), any::<u8>(), any::<bool>());
    let input = prop::sample::select(INPUTS.to_vec());
    ((times, stretches), (chances(), chances()), (counts(), counts()), numbers, input).prop_map(
        |((t, b), (c, d), (n, of), (x, y, low, high, pct, yes), input)| Material {
            t,
            b,
            c,
            d,
            n,
            of,
            x,
            y,
            low,
            high,
            pct,
            yes,
            input,
        },
    )
}

fn any_time() -> impl Strategy<Value = UnixTime> {
    any::<i64>().prop_map(UnixTime)
}

/// 2026 and 2027.
fn soon() -> impl Strategy<Value = UnixTime> {
    (1_767_225_600_i64..1_830_297_600).prop_map(UnixTime)
}

fn check_is_a_sentence(line: &str) -> Result<(), TestCaseError> {
    prop_assert!(line.starts_with(|c: char| c.is_ascii_uppercase() || c.is_ascii_digit()), "{line}");
    prop_assert!(line.ends_with('.') && !line.ends_with(".."), "{line}");
    prop_assert!(!line.contains("  ") && !line.contains(" .") && !line.contains(" ,"), "{line}");
    prop_assert!(!line.contains("NaN") && !line.contains("inf ") && !line.contains("()"), "{line}");
    Ok(())
}

fn lines(say: &Say, now: UnixTime, clock: &dyn LocalClock) -> (String, Vec<String>) {
    let ctx = witty_at(now, clock);
    (EnGb.plain(say, &ctx), EnGb.witty(say, &ctx))
}

#[test]
fn the_property_tests_try_every_fact() {
    let (t, c) = (UnixTime(0), pct(50));
    let any = Material {
        t,
        b: Between::new(t, t),
        c,
        d: c,
        n: 1,
        of: 1,
        x: 1.0,
        y: 1.0,
        low: 1,
        high: 2,
        pct: 1,
        yes: true,
        input: INPUTS[0],
    };
    let tried: Vec<&str> = one_of_each(&any).iter().map(kind).collect();
    assert_eq!(tried, KINDS);
}

/// Every hour of the next fortnight, with the longest numbers a forecast can hold.
#[test]
fn lines_stay_short() {
    let days = ["2026-11-10T09:00:00Z", "2026-09-25T09:00:00Z"];
    let hours = days.iter().flat_map(|now| (0..14 * 24).map(move |ahead| (utc(now), ahead)));
    for (now, ahead) in hours {
        for long in [1, 2, 3, 6, 11, 12, 13, 24] {
            let from = now.plus(ahead * HOUR);
            let to = from.plus(long * HOUR);
            let m = Material {
                t: from,
                b: Between::new(from, to),
                c: pct(80),
                d: pct(30),
                n: 22,
                of: 55,
                x: 29.9,
                y: 30.0,
                low: -12,
                high: -10,
                pct: 100,
                yes: false,
                input: Input::Warnings,
            };
            // Past the weekdays, both ends of a night need a date.
            let (most_plain, most_witty) = if to.since(now) < 6 * DAY { (110, 160) } else { (125, 180) };
            for say in one_of_each(&m) {
                let (plain, witty) = lines(&say, now, &London);
                assert!(plain.chars().count() <= most_plain, "{}: {plain}", plain.chars().count());
                for line in witty {
                    assert!(line.chars().count() <= most_witty, "{}: {line}", line.chars().count());
                }
            }
        }
    }
}

proptest! {
    #[test]
    fn any_input_at_all_makes_a_sentence(
        m in material(
            prop_oneof![any_time(), soon()],
            prop_oneof![(any_time(), any_time()), (soon(), soon())].prop_map(|(a, b)| Between::new(a, b)),
        ),
        now in prop_oneof![any_time(), soon()],
        quarter_hours in -48i64..=56,
    ) {
        for say in one_of_each(&m) {
            for clock in [&London as &dyn LocalClock, &Offset(quarter_hours * 15 * MINUTE)] {
                let (plain, witty) = lines(&say, now, clock);
                check_is_a_sentence(&plain)?;
                for line in witty {
                    check_is_a_sentence(&line)?;
                    prop_assert!(line.starts_with(&plain), "{line}");
                }
            }
        }
    }

    #[test]
    fn the_end_of_a_stretch_reads_later_than_its_start(now in soon(), from in soon(), hours in 1i64..=48) {
        let b = Between::new(from.hour_floor(), from.hour_floor().plus(hours * HOUR));
        let (line, _) = lines(&Say::SunToday { window: b }, now, &London);
        if let Some((start, rest)) = line.split_once("from ").and_then(|(_, r)| r.split_once(" to ")) {
            let end = rest.split(',').next().unwrap_or(rest);
            prop_assert!(!end.starts_with(&format!("{start} ")), "{line}");
            prop_assert!(hours < 24 || start != end, "{line}");
        } else {
            // A whole day, or the hour that comes twice when the clocks go back.
            let whole = (23..=25).contains(&hours) && line.contains(" sun all day ");
            prop_assert!(whole || hours == 1 && line.contains(" sun about 1am "), "{line}");
        }
    }
}
