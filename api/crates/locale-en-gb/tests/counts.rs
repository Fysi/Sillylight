//! Singular, plural, none, all, and nothing to count.
#![allow(clippy::unwrap_used)]

mod common;

use common::{INPUTS, pct, plain, span, utc};
use sl_core::{Input, RainEvent, Say};

const NOW: &str = "2026-11-10T09:00:00Z";

fn say(say: Say) -> String {
    plain(NOW, say)
}

#[test]
fn eighty_takes_an() {
    let words = |p| say(Say::MomentFinal { dry: pct(p) });
    for p in (5..=95).step_by(5) {
        let article = if p == 80 || p == 85 { "an" } else { "a" };
        assert_eq!(words(p), format!("This is our final answer: {article} {p}% chance of staying dry."));
    }
}

#[test]
fn versions_of_a_moment() {
    let covers = span("2026-11-14T12:00:00Z", "2026-11-14T18:00:00Z");
    for (dry, of, words) in [
        (13, 18, "13 of 18 versions stay dry from midday to 6pm on Saturday."),
        (1, 18, "1 of 18 versions stays dry from midday to 6pm on Saturday."),
        (0, 18, "None of the 18 versions stay dry from midday to 6pm on Saturday."),
        (18, 18, "All 18 versions stay dry from midday to 6pm on Saturday."),
        (1, 1, "The only version stays dry from midday to 6pm on Saturday."),
        (0, 1, "The only version does not stay dry from midday to 6pm on Saturday."),
        (2, 2, "Both versions stay dry from midday to 6pm on Saturday."),
        (1, 2, "1 of 2 versions stays dry from midday to 6pm on Saturday."),
        (0, 2, "Neither version stays dry from midday to 6pm on Saturday."),
        (0, 0, "We have no versions to count yet."),
    ] {
        assert_eq!(say(Say::MomentCount { dry, of, covers }), words);
    }
}

#[test]
fn a_wet_verdict_counts_the_wet_versions() {
    let settled = |dry, dry_versions, of| say(Say::MomentSettled { dry, dry_versions, of });
    assert_eq!(settled(true, 17, 18), "The forecast has settled on dry: 17 of 18 versions agree.");
    assert_eq!(settled(false, 1, 18), "The forecast has settled on rain: 17 of 18 versions agree.");
    assert_eq!(settled(false, 17, 18), "The forecast has settled on rain: 1 of 18 versions agrees.");
    assert_eq!(settled(false, 0, 1), "The forecast has settled on rain: the only version agrees.");
    assert_eq!(settled(true, 0, 0), "The forecast has settled on dry.");
    let flipped = |dry, dry_versions, of| say(Say::MomentFlipped { dry, dry_versions, of });
    let changed = "The forecast has changed its mind and now leans towards";
    assert_eq!(flipped(true, 12, 18), format!("{changed} dry: 12 of 18 versions agree."));
    assert_eq!(flipped(false, 6, 18), format!("{changed} rain: 12 of 18 versions agree."));
    assert_eq!(flipped(false, 0, 0), format!("{changed} rain."));
    let toss_up = |dry_versions, of| say(Say::MomentTossUp { dry_versions, of });
    assert_eq!(toss_up(9, 18), "Too close to call: 9 of 18 versions stay dry.");
    assert_eq!(toss_up(0, 0), "Too close to call: it could be dry or wet.");
}

#[test]
fn track_records() {
    for (happened, of, words) in [
        (34, 50, "When we said about 70%, it rained 34 times in 50."),
        (1204, 1730, "When we said about 70%, it rained 1,204 times in 1,730."),
        (2, 12, "When we said about 70%, it rained twice in 12."),
        (1, 12, "When we said about 70%, it rained once in 12."),
        (0, 12, "When we said about 70%, it stayed dry all 12 times."),
        (12, 12, "When we said about 70%, it rained all 12 times."),
        (2, 2, "When we said about 70%, it rained both times."),
        (1, 1, "When we said about 70%, it rained that one time."),
        (0, 1, "When we said about 70%, it stayed dry that one time."),
        (0, 0, "We have not checked any calls of about 70% yet."),
    ] {
        assert_eq!(say(Say::TrackRecord { chance: pct(70), happened, of }), words);
    }
}

#[test]
fn scores() {
    // Only firm calls are scored (`Chance::is_firm`), so the words may not claim the rest.
    for (right, of, words) in [
        (37, 41, "We got 37 of our 41 firm calls right."),
        (1, 41, "We got 1 of our 41 firm calls right."),
        (41, 41, "We got all 41 of our firm calls right."),
        (0, 41, "We got all 41 of our firm calls wrong."),
        (2, 2, "We got both our firm calls right."),
        (1, 1, "We got our only firm call right."),
        (0, 1, "We got our only firm call wrong."),
        (0, 0, "We have not checked any firm calls here yet."),
    ] {
        assert_eq!(say(Say::Score { right, of, undecided: 0 }), words);
    }
    let early = |right, of| say(Say::TooEarlyToScore { right, of, undecided: 0 });
    assert_eq!(early(3, 4), "Too early to score us: so far we have got 3 of our 4 firm calls right.");
    assert_eq!(early(0, 0), "Too early to score us: no firm calls have been checked yet.");
    // "Our only firm call" and "all of ours" would not be true when there were more.
    for (right, of, undecided, words) in [
        (8, 10, 3, "We got 8 of our 10 firm calls right, and 3 more could not be judged."),
        (10, 10, 1, "We got 10 firm calls right, and 1 more could not be judged."),
        (0, 2, 1, "We got 2 firm calls wrong, and 1 more could not be judged."),
        (1, 1, 2, "We got 1 firm call right, and 2 more could not be judged."),
    ] {
        assert_eq!(say(Say::Score { right, of, undecided }), words);
    }
    assert_eq!(
        say(Say::TooEarlyToScore { right: 3, of: 4, undecided: 2 }),
        "Too early to score us: so far we have got 3 of our 4 firm calls right, and 2 more could not be judged."
    );
    let clean = |days| say(Say::NoMisses { days });
    assert_eq!(clean(14), "No misses in the 14 days we have checked.");
    assert_eq!(clean(1), "No misses in the one day we have checked.");
    assert_eq!(clean(0), "We have not checked any days here yet.");
}

#[test]
fn ages_and_drying_times() {
    let age = |hours| say(Say::OldForecast { hours });
    assert_eq!(age(0), "This forecast is less than an hour old.");
    assert_eq!(age(1), "This forecast is an hour old.");
    assert_eq!(age(7), "This forecast is 7 hours old.");
    let hang = span("2026-11-10T10:00:00Z", "2026-11-10T15:00:00Z");
    let dries = |dry_in_h| say(Say::WashingOut { hang, dry_in_h });
    let hung = "Washing hung out from 10am to 3pm today should dry";
    assert_eq!(dries(3.4), format!("{hung} in about 3 hours."));
    assert_eq!(dries(1.2), format!("{hung} in about an hour."));
    assert_eq!(dries(0.2), format!("{hung} in about an hour."));
    // No number is better than a made-up one.
    for unknown in [f32::NAN, f32::INFINITY, 0.0, -2.0] {
        assert_eq!(dries(unknown), format!("{hung}."), "{unknown}");
    }
}

#[test]
fn units() {
    let peak = utc("2026-11-10T15:00:00Z");
    let gusts = |gust_ms| say(Say::StrongWind { gust_ms, peak });
    // 20 m/s is 44.7 mph and 25 m/s is 55.9 mph (Met Office Beaufort scale: 21 m/s is 47 mph).
    assert_eq!(
        gusts(20.0),
        "There could be strong gusts of around 45mph, at their worst at about 3pm today."
    );
    assert_eq!(
        gusts(25.0),
        "There could be strong gusts of around 55mph, at their worst at about 3pm today."
    );
    assert_eq!(gusts(f32::NAN), "There could be strong gusts, at their worst at about 3pm today.");
    let range = |low_c, high_c| say(Say::Temperatures { low_c, high_c, day: peak });
    assert_eq!(range(3, 9), "Between 3 and 9°C today.");
    assert_eq!(range(-3, -1), "Between minus 3 and minus 1°C today.");
    assert_eq!(range(0, 0), "About 0°C all day today.");
    let above = |height_m| say(Say::Overhead { height_m });
    let kinds = "over this spot: a roof, a tree or a parked van.";
    assert_eq!(above(2.6), format!("The scan saw something about 3 metres up {kinds}"));
    assert_eq!(above(1.0), format!("The scan saw something about 1 metre up {kinds}"));
    assert_eq!(above(0.2), format!("The scan saw something {kinds}"));
}

#[test]
fn where_the_rainbow_is() {
    let radar_at = utc("2026-11-10T14:35:00Z");
    let rainbow = |bearing_deg, top_deg| {
        let text = say(Say::RainbowNow { bearing_deg, top_deg, radar_at });
        let place = text.strip_prefix("Possible rainbow ").unwrap();
        place.strip_suffix(", going by radar at 2:35pm.").unwrap().to_owned()
    };
    for (bearing, words) in [
        (0.0, "low in the north"),
        (22.4, "low in the north"),
        (22.6, "low in the north-east"),
        (90.0, "low in the east"),
        (135.0, "low in the south-east"),
        (180.0, "low in the south"),
        (225.0, "low in the south-west"),
        (270.0, "low in the west"),
        (315.0, "low in the north-west"),
        (337.6, "low in the north"),
        (-45.0, "low in the north-west"),
        (f32::NAN, "low opposite the sun"),
    ] {
        assert_eq!(rainbow(bearing, 5.0), words, "{bearing}");
    }
    // Of the 90 degrees from the horizon to straight up. The top is never above 42.
    assert_eq!(rainbow(45.0, 22.5), "in the north-east, about a quarter of the way up the sky");
    assert_eq!(rainbow(45.0, 30.0), "in the north-east, about a third of the way up the sky");
    assert_eq!(rainbow(45.0, 41.0), "in the north-east, nearly halfway up the sky");
    assert_eq!(rainbow(45.0, f32::NAN), "in the north-east");
}

#[test]
fn a_missing_hazard_is_not_a_quiet_one() {
    let mut lines: Vec<String> = INPUTS.map(|input| say(Say::Missing { input })).into();
    for (input, hazard) in [
        (Input::Snow, "snow"),
        (Input::Lightning, "lightning"),
        (Input::Gusts, "gusts"),
        (Input::Wind, "wind"),
        (Input::Visibility, "fog"),
        (Input::Rain, "rain"),
        (Input::Temperature, "ice or heat"),
        (Input::FeelsLike, "harsh cold or heat"),
    ] {
        let line = say(Say::Missing { input });
        assert!(line.contains("cannot rule") && line.contains(&format!("{hazard} out")), "{line}");
    }
    lines.sort();
    lines.dedup();
    assert_eq!(lines.len(), INPUTS.len(), "each input has its own words");
}

/// The engine raises these at a cautious limit, as low as a 1 in 10 chance.
#[test]
fn a_hazard_that_comes_without_its_chance_is_not_called_likely() {
    let window = span("2026-11-10T14:00:00Z", "2026-11-10T17:00:00Z");
    let peak = utc("2026-11-10T15:00:00Z");
    for (hazard, words) in [
        (Say::HeavyRain { window, chance: None }, "There is a risk of heavy rain between 2 and 5pm today."),
        (Say::Fog { window, chance: None }, "There is a risk of fog between 2 and 5pm today."),
        (
            Say::StrongWind { gust_ms: 23.0, peak },
            "There could be strong gusts of around 50mph, at their worst at about 3pm today.",
        ),
        (Say::Cold { feels_c: -9, day: peak }, "It could feel as cold as minus 9°C today."),
    ] {
        assert_eq!(say(hazard), words);
    }
}

#[test]
fn a_chance_goes_with_its_own_words() {
    let window = span("2026-11-10T14:00:00Z", "2026-11-10T17:00:00Z");
    assert_eq!(
        say(Say::Disagreement { forecast: pct(70), outlook: pct(30), window }),
        "We put 0.5mm of rain at 70% from 2 to 5pm today, but a second opinion says 30%."
    );
    let snow = |percent| say(Say::Snow { window, chance: pct(percent) });
    assert_eq!(snow(50), "Snow is possible between 2 and 5pm today, with a 50% chance.");
    assert_eq!(snow(55), "Snow is likely between 2 and 5pm today, with a 55% chance.");
    let showers = |percent| say(Say::Showers { window, chance: pct(percent) });
    assert_eq!(showers(50), "Showers are possible between 2 and 5pm today, with a 50% chance of rain.");
    assert_eq!(showers(55), "Showers on and off between 2 and 5pm today, with a 55% chance of rain.");
    let chance = Some(pct(20));
    assert_eq!(
        say(Say::HeavyRain { window, chance }),
        "There is a 20% chance of heavy rain between 2 and 5pm today."
    );
    assert_eq!(say(Say::Fog { window, chance }), "There is a 20% chance of fog between 2 and 5pm today.");
    assert_eq!(
        say(Say::Ice { night: utc("2026-11-10T23:00:00Z"), chance: pct(85) }),
        "There is an 85% chance the ground freezes tonight, which turns wet roads and pavements icy."
    );
}

#[test]
fn a_miss_says_what_was_said_and_what_happened() {
    let day = utc("2026-11-05T12:00:00Z");
    let event = RainEvent::over(12);
    let miss =
        |chance, rained| say(Say::WorstMiss { day, chance: pct(chance), event, rained, replayed: false });
    assert_eq!(miss(10, true), "Our worst miss: on Thursday we gave rain a 10% chance, and it rained.");
    assert_eq!(miss(85, false), "Our worst miss: on Thursday we gave rain an 85% chance, and it stayed dry.");
    assert_eq!(
        say(Say::WorstMiss { day, chance: pct(10), event, rained: true, replayed: true }),
        "The worst miss, replayed from the archive: on Thursday the forecast gave rain a 10% chance, and it rained."
    );
}

/// The forecast's own chance is of 0.2 mm, so anybody would take a chance without an amount for that one.
#[test]
fn a_miss_about_another_amount_of_rain_names_it() {
    let day = utc("2026-11-05T12:00:00Z");
    let event = RainEvent { min_mm_e2: 50, period_h: 12 };
    let miss = |rained, replayed| say(Say::WorstMiss { day, chance: pct(10), event, rained, replayed });
    assert_eq!(
        miss(true, false),
        "Our worst miss: on Thursday we gave 0.5mm of rain a 10% chance, and it rained."
    );
    assert!(miss(false, true).ends_with("the forecast gave 0.5mm of rain a 10% chance, and it stayed dry."));
}
