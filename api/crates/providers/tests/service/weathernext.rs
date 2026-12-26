use crate::fake::{Fake, INVENTED, Kind, RECORDED, greenwich, open_meteo};
use sl_core::{
    Cell, Fault, Job, LicenceClass, Outlook, OutlookPart, OutlookSource, UnixTime,
    time::{DAY, HOUR, MINUTE},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

async fn ask(fake: &Fake, weathernext: bool, country: Option<&str>) -> Outlook {
    open_meteo(weathernext).outlook(&fake.ports(), greenwich(), country, fake.now()).await.unwrap()
}

fn credits_weathernext(outlook: &Outlook) -> bool {
    outlook.sources.iter().any(|s| s.class == LicenceClass::WeatherNext)
}

/// The averages of the three open systems, from the separate calculation in `outlook.rs`, with the invented value
/// as a fourth: (3 × 5.617 + 13.57) / 4 = 7.605, (3 × 11.094 + 17.93) / 4 = 12.803, (3 × 5.786 + 21.37) / 4 = 9.682,
/// (3 × 63.833 + 98.76) / 4 = 72.565 and (3 × 0.673 + 0.97) / 4 = 0.747.
#[tokio::test]
async fn it_is_one_equal_voice_among_the_systems() {
    let with = ask(&Fake::at(RECORDED), true, Some("GB")).await;
    let part = &with.parts[5];
    assert_eq!((part.low_c, part.high_c), (Some(8), Some(13)));
    assert_eq!((part.wind_ms, part.cloud_pct), (Some(10), Some(70)));
    assert_eq!(part.rain.unwrap().percent(), 75);
    assert_eq!((part.systems, part.includes_weathernext), (4, true));
}

#[tokio::test]
async fn googles_words_stand_beside_every_blend_that_has_it() {
    let with = ask(&Fake::at(RECORDED), true, Some("GB")).await;
    assert!(with.includes_weathernext);
    let source = with.sources.iter().find(|s| s.id == "weathernext").unwrap();
    // Section 4(b) of the terms, copied from the PDF.
    let words = "© 2024-6 Google LLC, whose machine learning models were used to create the experimental data made \
                 available under the following licence terms \
                 https://storage.googleapis.com/weathernext-public/terms-of-use.pdf. This data is intended for \
                 experimental modelling only and is not intended, validated, or approved for real world use.";
    assert!(source.credit.ends_with(words));
    assert!(source.credit.starts_with("Google WeatherNext 3"));
    // Sunshine never has it.
    assert!(with.sunshine.sources.iter().all(|s| s.class == LicenceClass::Open));
    assert_eq!(with.sunshine, ask(&Fake::at(RECORDED), false, Some("GB")).await.sunshine);
}

#[tokio::test]
async fn callers_from_some_countries_or_from_nowhere_get_the_blend_without_it() {
    let fake = Fake::at(RECORDED);
    let with = ask(&fake, true, Some("GB")).await;
    let plain = ask(&Fake::at(RECORDED), false, Some("GB")).await;
    assert_ne!(with.parts, plain.parts);
    for country in [Some("JP"), Some("KR"), Some("ID"), Some("XX"), None] {
        let without = ask(&fake, true, country).await;
        assert_eq!(without, plain, "{country:?}");
        assert!(!without.includes_weathernext && !credits_weathernext(&without));
    }
    assert_eq!(fake.service().count(Kind::WeatherNext), 1, "all from the same stored rows");
}

#[tokio::test]
async fn it_never_speaks_without_two_others() {
    // No open system has any means, only rain. So it may only speak about rain.
    let fake = Fake::at(RECORDED);
    fake.fail(Kind::Means, Fault::Timeout);
    let only_rain = ask(&fake, true, Some("GB")).await;
    let silent = |p: &sl_core::OutlookPart| p.low_c.is_none() && p.wind_ms.is_none() && p.cloud_pct.is_none();
    assert!(only_rain.parts.iter().all(silent));
    assert!(only_rain.includes_weathernext);

    // Nothing from the others at all: no answer, although its own values are there.
    let fake = Fake::at(RECORDED);
    fake.fail(Kind::Means, Fault::Timeout);
    fake.fail(Kind::Rain, Fault::Timeout);
    let source = open_meteo(true);
    assert!(source.outlook(&fake.ports(), greenwich(), Some("GB"), fake.now()).await.is_err());
    assert_eq!(fake.private_rows(), 1);

    // One other is not enough.
    let fake = Fake::at(RECORDED);
    for id in
        ["ncep_gefs05_ensemble_mean", "ecmwf_aifs025_ensemble_mean", "ncep_gefs05", "ecmwf_aifs025_ensemble"]
    {
        fake.service().late.insert(id, 40);
    }
    let beside_one = ask(&fake, true, Some("GB")).await;
    assert!(!beside_one.includes_weathernext && !credits_weathernext(&beside_one));
    assert!(beside_one.parts.iter().all(|p| p.systems == 1 && !p.includes_weathernext));
}

#[tokio::test]
async fn a_late_run_of_it_is_left_out() {
    let fake = Fake::at(RECORDED);
    fake.service().late.insert("google_weathernext3_ensemble_mean", 30);
    assert!(!ask(&fake, true, Some("GB")).await.includes_weathernext);
}

/// Makes every answer about temperature and rain another one than the last, as real runs are.
fn every_open_run_differs(fake: &Fake) {
    let (means, rain) = (AtomicU32::new(0), AtomicU32::new(0));
    let warmer = |name: &str| name.starts_with("temperature_2m_") && !name.contains("spread");
    fake.edit(Kind::Means, move |body| {
        let nth = f64::from(means.fetch_add(1, Relaxed));
        add(body, warmer, |celsius| celsius + 2.0 * nth);
    });
    fake.edit(Kind::Rain, move |body| {
        let nth = f64::from(rain.fetch_add(1, Relaxed));
        add(body, |name| name.starts_with("precipitation"), |mm| mm + 0.2 * nth);
    });
}

fn add(body: &mut serde_json::Value, which: fn(&str) -> bool, change: impl Fn(f64) -> f64) {
    for (_, column) in body["hourly"].as_object_mut().unwrap().iter_mut().filter(|(name, _)| which(name)) {
        for value in column.as_array_mut().unwrap() {
            *value = value.as_f64().map(&change).into();
        }
    }
}

/// Lets two days pass in steps of half an hour, with a refresh in each. Shows what callers in the UK and in Japan get.
async fn watch_two_days(fake: &Fake, mut look: impl FnMut(Outlook, Outlook)) {
    for _ in 0..2 * 48 {
        let _ = open_meteo(true).refresh(&fake.ports(), greenwich(), fake.now()).await;
        look(ask(fake, true, Some("GB")).await, ask(fake, true, Some("JP")).await);
        fake.advance(30 * MINUTE);
    }
}

/// Anybody can get the open runs. So a second average beside the same run of WeatherNext 3 would narrow down what
/// that run says, and a third one more.
#[tokio::test]
async fn each_run_of_it_is_blended_with_one_set_of_open_runs() {
    let (fake, open_only) = (Fake::at(RECORDED), Fake::at(RECORDED));
    every_open_run_differs(&fake);
    every_open_run_differs(&open_only);
    let day = RECORDED.day_floor().plus(5 * DAY);
    // What was published about that day, by how many runs of WeatherNext 3 there had been.
    let mut published: BTreeMap<usize, Vec<(UnixTime, OutlookPart)>> = BTreeMap::new();
    let mut open = Vec::new();
    watch_two_days(&fake, |with, without| {
        assert!(with.includes_weathernext && !without.includes_weathernext);
        // Above 30 hours the engine calls an outlook old and compares nothing with it.
        assert!(fake.now().since(with.issued_at) <= 28 * HOUR);
        let about_the_day = with.parts.into_iter().filter(|p| p.window.from >= day).take(4);
        let blends = published.entry(fake.service().count(Kind::WeatherNext)).or_insert_with(|| {
            assert_eq!(
                with.issued_at, without.issued_at,
                "a new run is blended with the newest of the others"
            );
            Vec::new()
        });
        for blend in about_the_day.map(|part| (with.issued_at, part)) {
            if !blends.contains(&blend) {
                blends.push(blend);
            }
        }
        open.push(without);
    })
    .await;
    let runs = [Kind::WeatherNext, Kind::Means, Kind::Rain].map(|kind| fake.service().count(kind));
    assert_eq!(
        (published.len(), runs),
        (9, [9, 5, 5]),
        "one now, then four a day of it and two of the others"
    );
    for (nth, blends) in &published {
        assert_eq!(blends.len(), 4, "run {nth}: one blend for each part of the day, and not {blends:?}");
    }

    // Whoever may not have it gets each open run as soon as it is there.
    let mut seen = open.into_iter();
    for _ in 0..2 * 48 {
        let _ = open_meteo(false).refresh(&open_only.ports(), greenwich(), open_only.now()).await;
        assert_eq!(seen.next().unwrap(), ask(&open_only, false, None).await);
        open_only.advance(30 * MINUTE);
    }
}

/// The others go on when no new run of it comes. Once those it was blended with are more than a day behind, it goes.
#[tokio::test]
async fn a_stuck_run_of_it_does_not_hold_the_others_back() {
    let fake = Fake::at(RECORDED);
    ask(&fake, true, Some("GB")).await;
    // Its run from noon comes at 21:40, and theirs an hour and a half later.
    fake.advance(10 * HOUR);
    open_meteo(true).refresh(&fake.ports(), greenwich(), fake.now()).await.unwrap();
    fake.fail(Kind::WeatherNext, Fault::Timeout);
    let mut lags = BTreeSet::new();
    watch_two_days(&fake, |with, without| {
        lags.insert((without.issued_at.since(with.issued_at) / HOUR, with.includes_weathernext));
        assert!(with.includes_weathernext || with == without);
    })
    .await;
    assert_eq!(lags, [(0, false), (0, true), (12, true), (24, true)].into());
}

/// Temperatures come later than the rest. They are blended when they are there, and the rain stays as it was.
#[tokio::test]
async fn what_was_missing_beside_it_is_added_later() {
    let fake = Fake::at(RECORDED);
    fake.fail(Kind::Means, Fault::Timeout);
    let first = ask(&fake, true, Some("GB")).await;
    assert_eq!((first.parts[5].low_c, first.parts[5].systems), (None, 4));
    fake.heal();
    fake.advance(2 * MINUTE);
    open_meteo(true).refresh(&fake.ports(), greenwich(), fake.now()).await.unwrap();
    let whole = ask(&fake, true, Some("GB")).await;
    assert_eq!((whole.parts[5].low_c, whole.parts[5].systems), (Some(8), 4));
    assert_eq!(whole.parts[5].rain, first.parts[5].rain);
    assert_eq!(fake.service().count(Kind::WeatherNext), 1);
}

/// The next answer would blend the same run with other tables.
#[tokio::test]
async fn it_is_left_out_when_it_cannot_be_stored() {
    let fake = Fake::at(RECORDED);
    let ports = fake.read_only_ports();
    let outlook = open_meteo(true).outlook(&ports, greenwich(), Some("GB"), fake.now()).await.unwrap();
    assert!(!outlook.includes_weathernext && outlook.parts[5].systems == 3);
}

/// The invented values can be told from everything else, so any copy of one outside its own rows is a leak.
#[tokio::test]
async fn raw_values_are_nowhere_but_in_their_own_rows() {
    let recordings = [include_str!("../fixtures/means.json"), include_str!("../fixtures/rain.json")].concat();
    let traces: Vec<String> = INVENTED.iter().map(|(_, _, value)| value.to_string()).collect();
    assert!(traces.iter().all(|trace| !recordings.contains(trace)), "the traces must be unique");

    let fake = Fake::at(RECORDED);
    let answer = ask(&fake, true, Some("GB")).await;
    // One more that fails, for the logs.
    fake.edit(Kind::WeatherNext, |body| body["hourly"]["cloud_cover"][3] = 9876.into());
    fake.advance(8 * HOUR);
    let _ = open_meteo(true).refresh(&fake.ports(), greenwich(), fake.now()).await;
    assert!(!fake.world.state().faults.is_empty());

    let private = |line: &&str| line.starts_with("cache weathernext/");
    let said = fake.world.everything_said();
    let rows: String = said.lines().filter(private).collect();
    let rest: String = said.lines().filter(|line| !private(line)).collect::<Vec<_>>().join("\n");
    let answer = format!("{answer:?}");
    for trace in &traces {
        assert!(rows.contains(trace), "{trace} should be in the private rows");
        assert!(!rest.contains(trace) && !answer.contains(trace), "{trace} leaked");
    }
    assert!(!rest.contains("9876"));
}

/// No blend is ever stored, so deleting the raw rows deletes everything of it.
#[tokio::test]
async fn whatever_else_is_stored_is_the_same_without_it() {
    let (with, without) = (Fake::at(RECORDED), Fake::at(RECORDED));
    ask(&with, true, Some("GB")).await;
    ask(&without, false, Some("GB")).await;
    let mut stored = with.stored();
    // When its newest run came out. That is not one of its values.
    stored.remove("outlook/v1/run/google_weathernext3_ensemble_mean").unwrap();
    assert_eq!(stored, without.stored());
}

#[tokio::test]
async fn one_switch_turns_it_off_and_gets_it_deleted() {
    let fake = Fake::at(RECORDED);
    let ports = fake.ports();
    ask(&fake, true, Some("GB")).await;
    let edinburgh = Cell::parse("55.95", "-3.19").unwrap();
    open_meteo(true).outlook(&ports, edinburgh, Some("GB"), fake.now()).await.unwrap();
    assert_eq!(fake.private_rows(), 2);
    assert_eq!(open_meteo(true).plan_jobs(&ports, fake.now()).await.unwrap(), []);

    // Off: not used from this moment on, although it is still stored, and never asked for again.
    let off = open_meteo(false);
    let asked = fake.service().count(Kind::WeatherNext);
    let without = ask(&fake, false, Some("GB")).await;
    assert!(!without.includes_weathernext && !credits_weathernext(&without));
    fake.advance(DAY);
    off.refresh(&ports, greenwich(), fake.now()).await.unwrap();
    assert_eq!(fake.service().count(Kind::WeatherNext), asked);

    // The job may never run, so it is planned until nothing is left.
    let open = fake.stored();
    for _ in 0..2 {
        assert_eq!(off.plan_jobs(&ports, fake.now()).await.unwrap(), [Job::PurgeWeatherNext]);
    }
    off.purge_weathernext(&ports).await.unwrap();
    assert_eq!(fake.private_rows(), 0);
    assert_eq!(fake.stored(), open, "nothing else is touched");
    assert_eq!(off.plan_jobs(&ports, fake.now()).await.unwrap(), []);
    off.purge_weathernext(&ports).await.unwrap();
}

/// A listing returns 1,000 keys at most.
#[tokio::test]
async fn a_purge_gets_through_more_rows_than_one_listing_shows() {
    let fake = Fake::at(RECORDED);
    let ports = fake.ports();
    for n in 0..2_500 {
        ports.cache.put(&format!("weathernext/v1/{n}"), "raw".into(), 600).await.unwrap();
    }
    let off = open_meteo(false);
    let mut runs = 0;
    while off.plan_jobs(&ports, fake.now()).await.unwrap() == [Job::PurgeWeatherNext] {
        let done = off.purge_weathernext(&ports).await.is_ok();
        runs += 1;
        assert_eq!(done, fake.private_rows() == 0, "it never says that it is done when it is not");
    }
    assert_eq!((runs, fake.private_rows()), (3, 0));
}

/// Real values, which must never be published. Put an answer to the same request in the folder that git ignores.
#[tokio::test]
#[ignore = "needs a real answer in tests/private/weathernext.json"]
async fn a_real_answer_has_the_shape_of_the_invented_one() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/private/weathernext.json");
    let real: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let day = UnixTime(real["hourly"]["time"][0].as_i64().unwrap());
    let fake = Fake::at(day.plus(12 * HOUR));
    fake.edit(Kind::WeatherNext, move |body| {
        for (invented, real) in
            [(&body["hourly_units"], &real["hourly_units"]), (&body["hourly"], &real["hourly"])]
        {
            let names = |v: &serde_json::Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
            assert_eq!(names(invented), names(real));
        }
        *body = real.clone();
    });
    let outlook = ask(&fake, true, Some("GB")).await;
    assert!(outlook.parts.iter().all(|p| p.includes_weathernext && p.systems == 4));
}
