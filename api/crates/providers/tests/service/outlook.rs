use crate::fake::{DATA, Fake, Kind, RECORDED, greenwich, open_meteo};
use futures_util::future::join_all;
use sl_core::{
    Cell, Error, Fault, Input, Job, LicenceClass, Outlook, OutlookPart, OutlookSource, UnixTime,
    time::{DAY, HOUR, MINUTE},
};

async fn outlook(fake: &Fake) -> Outlook {
    open_meteo(false).outlook(&fake.ports(), greenwich(), None, fake.now()).await.unwrap()
}

fn numbers(part: &OutlookPart) -> [i32; 5] {
    [
        part.low_c.unwrap().into(),
        part.high_c.unwrap().into(),
        part.wind_ms.unwrap().into(),
        part.cloud_pct.unwrap().into(),
        part.rain.unwrap().percent().into(),
    ]
}

/// Worked out separately from the same recordings in Python, with the average wind speed as a plain sum over a
/// two-dimensional bell curve. Low, high, wind, cloud and chance of rain before rounding:
/// 11.911 13.727 3.860 72.722 0.007; 11.117 12.917 3.875 77.889 0.000; 5.617 11.094 5.786 63.833 0.673;
/// 4.152 8.215 5.443 47.778 0.098; 1.412 12.440 4.816 76.722 0.272.
#[tokio::test]
async fn the_recorded_day_gives_what_a_separate_calculation_gives() {
    let outlook = outlook(&Fake::at(RECORDED)).await;
    let expected = [
        (0, [12, 14, 4, 70, 5]),
        (1, [11, 13, 4, 80, 5]),
        (5, [6, 11, 6, 60, 65]),
        (20, [4, 8, 5, 50, 10]),
        (53, [1, 12, 5, 80, 25]),
    ];
    for (n, expected) in expected {
        assert_eq!(numbers(&outlook.parts[n]), expected, "part {n}");
        assert_eq!(outlook.parts[n].systems, 3);
    }
    assert_eq!(outlook.issued_at, RECORDED.day_floor(), "the run at midnight");
    assert_eq!(outlook.missing, []);

    // The API stamps the average of an hour with its end: 131.67 W/m² for the hour from 12, 113.67 for the next.
    let sunshine = &outlook.sunshine.hours;
    assert_eq!(sunshine.len(), 14 * 24 - 12, "from noon today to the end of the last part");
    assert_eq!(sunshine[0].at, RECORDED.hour_floor());
    assert!((sunshine[0].shortwave_wm2 - 131.667).abs() < 0.01, "{:?}", sunshine[0]);
    assert!((sunshine[1].shortwave_wm2 - 113.667).abs() < 0.01, "{:?}", sunshine[1]);
}

#[tokio::test]
async fn everyone_is_credited_and_nobody_else() {
    let outlook = outlook(&Fake::at(RECORDED)).await;
    for sources in [&outlook.sources, &outlook.sunshine.sources] {
        let ids: Vec<&str> = sources.iter().map(|s| s.id.as_ref()).collect();
        assert_eq!(ids, ["open-meteo", "ecmwf", "noaa-gefs"]);
        assert!(sources.iter().all(|s| s.class == LicenceClass::Open && s.modified));
    }
}

/// The proof gave new places nothing for about 16 hours a day, and left out day 14 for up to 11.
#[tokio::test]
async fn a_new_place_gets_all_fourteen_days_at_any_hour() {
    for hour in 0..48 {
        let fake = Fake::at(RECORDED.day_floor().plus(hour * HOUR + 7 * MINUTE));
        let outlook = outlook(&fake).await;
        let first = UnixTime(fake.now().0.div_euclid(6 * HOUR) * 6 * HOUR);
        let last = fake.now().day_floor().plus(14 * DAY);
        assert_eq!(outlook.parts[0].window.from, first);
        assert_eq!(outlook.parts.last().unwrap().window.to, last, "hour {hour}");
        for (part, next) in outlook.parts.iter().zip(outlook.parts.iter().skip(1)) {
            assert_eq!((part.window.seconds(), part.window.to), (6 * HOUR, next.window.from));
        }
        for part in &outlook.parts {
            numbers(part);
            assert!(part.systems >= 2 && part.low_c <= part.high_c, "hour {hour}: {part:?}");
        }
    }
}

/// Answers from late yesterday are still in use this morning, and must hold all of today's fourteen days.
#[tokio::test]
async fn an_answer_from_yesterday_still_holds_all_fourteen_days() {
    let fake = Fake::at(RECORDED.day_floor().plus(DAY - 2 * MINUTE));
    outlook(&fake).await;
    fake.advance(9 * HOUR);
    let outlook = outlook(&fake).await;
    assert_eq!(outlook.parts.last().unwrap().window.to, fake.now().day_floor().plus(14 * DAY));
    outlook.parts.iter().for_each(|part| {
        numbers(part);
    });
    assert_eq!(fake.service().data_requests(), 2);
}

#[tokio::test]
async fn a_crowd_causes_one_fetch() {
    let fake = Fake::at(RECORDED);
    let (source, ports) = (open_meteo(true), fake.slow_ports());
    // The same quarter degree, though not the same cell.
    let cells = ["51.48", "51.50", "51.52"].map(|lat| Cell::parse(lat, "0.01").unwrap());
    let crowd = (0..60).map(|n| source.outlook(&ports, cells[n % 3], Some("GB"), fake.now()));
    let answers = join_all(crowd).await;
    assert_eq!(answers.iter().filter(|a| a.is_ok()).count(), 1);
    let busy = |a: &&Result<Outlook, Error>| matches!(a, Err(Error::Busy { retry_after_secs: 1..=5 }));
    assert_eq!(answers.iter().filter(busy).count(), 59);
    assert_eq!(fake.service().data_requests(), 3);

    // They come back, and it is there.
    let again = join_all((0..60).map(|_| source.outlook(&ports, cells[0], Some("GB"), fake.now()))).await;
    assert!(again.iter().all(Result::is_ok));
    assert_eq!(fake.service().data_requests(), 3);
    assert_eq!(fake.world.state().jobs, []);
}

#[tokio::test]
async fn a_stale_copy_is_served_at_once_and_one_refresh_is_queued() {
    let fake = Fake::at(RECORDED);
    outlook(&fake).await;
    // The run from noon is out at 22:59. Up to then nothing newer can exist.
    fake.advance(10 * HOUR);
    outlook(&fake).await;
    assert_eq!(fake.world.state().jobs, []);

    fake.advance(HOUR);
    let asked = fake.service().asked.len();
    for _ in 0..20 {
        assert_eq!(outlook(&fake).await.issued_at, RECORDED.day_floor(), "with its true age");
    }
    assert_eq!(fake.service().asked.len(), asked, "nobody waits for the provider");
    let cell = Cell::parse("51.50", "0").unwrap();
    assert_eq!(fake.world.state().jobs, [Job::RefreshOutlook { cell }]);

    open_meteo(false).refresh(&fake.ports(), cell, fake.now()).await.unwrap();
    assert_eq!(outlook(&fake).await.issued_at, RECORDED.day_floor().plus(12 * HOUR));
    assert_eq!(fake.world.state().jobs.len(), 1);
}

#[tokio::test]
async fn after_three_days_a_copy_is_too_old() {
    let fake = Fake::at(RECORDED);
    outlook(&fake).await;
    for kind in DATA {
        fake.fail(kind, Fault::Network);
    }
    fake.advance(3 * DAY - 1);
    let old = outlook(&fake).await;
    assert_eq!(old.issued_at, RECORDED.day_floor());
    // It ends where the last rain on record does.
    assert_eq!(old.parts.last().unwrap().window.to, RECORDED.day_floor().plus(378 * HOUR));
    fake.advance(1);
    let gone = open_meteo(false).outlook(&fake.ports(), greenwich(), None, fake.now()).await;
    assert_eq!(gone.err(), Some(Error::upstream("open-meteo", Fault::Network)));
}

#[tokio::test]
async fn nothing_is_paid_for_twice() {
    let fake = Fake::at(RECORDED);
    outlook(&fake).await;
    let (source, ports) = (open_meteo(false), fake.ports());
    for _ in 0..12 * 24 {
        fake.advance(5 * MINUTE);
        // Every five minutes, whether or not anything is due. Queues also deliver a message more than once.
        source.refresh(&ports, greenwich(), fake.now()).await.unwrap();
        let again = source.refresh(&ports, greenwich(), fake.now()).await;
        assert!(matches!(again, Ok(()) | Err(Error::Busy { .. })), "{again:?}");
    }
    // The first one and the runs from noon and midnight.
    assert_eq!([Kind::Means, Kind::Rain].map(|kind| fake.service().count(kind)), [3, 3]);
}

/// ECMWF's IFS is normally the last to come, about five hours after the first.
#[tokio::test]
async fn a_new_run_is_fetched_when_everybody_has_one_or_the_last_is_very_late() {
    for (late_h, ready_h) in [(0, 11), (1, 12), (8, 13)] {
        let fake = Fake::at(RECORDED);
        for id in ["ecmwf_ifs025_ensemble_mean", "ecmwf_ifs025_ensemble"] {
            fake.service().late.insert(id, late_h);
        }
        // NOAA's run from noon is out by now and the others are not, so the first answer is of mixed age.
        fake.set_now(RECORDED.day_floor().plus(20 * HOUR));
        outlook(&fake).await;
        let mut hours = 0;
        while fake.service().count(Kind::Rain) < 2 {
            fake.advance(10 * MINUTE);
            open_meteo(false).refresh(&fake.ports(), greenwich(), fake.now()).await.unwrap();
            hours = fake.now().since(RECORDED.day_floor().plus(12 * HOUR)) / HOUR;
            assert!(hours < 24);
        }
        assert_eq!(hours, ready_h, "IFS {late_h} hours late");
        let outlook = outlook(&fake).await;
        assert_eq!(outlook.parts[4].systems, 3, "a run from twelve hours before still counts");
    }
}

/// Open-Meteo's servers do not all switch at the same moment. ECMWF's run from midnight was announced at 11:01, so
/// until 11:11 an answer may still be from the run before, and must not pass for the new one.
#[tokio::test]
async fn a_run_that_is_still_spreading_does_not_count_yet() {
    let midnight = RECORDED.day_floor();
    let fake = Fake::at(midnight.plus(11 * HOUR + 5 * MINUTE));
    assert_eq!(outlook(&fake).await.issued_at, midnight.plus(-12 * HOUR));
    fake.advance(7 * MINUTE);
    open_meteo(false).refresh(&fake.ports(), greenwich(), fake.now()).await.unwrap();
    fake.advance(5 * MINUTE);
    open_meteo(false).refresh(&fake.ports(), greenwich(), fake.now()).await.unwrap();
    assert_eq!(outlook(&fake).await.issued_at, midnight);
}

/// One system stuck for days. The other two carry on, and WeatherNext 3 may still speak beside them.
#[tokio::test]
async fn a_system_that_is_days_behind_is_left_out() {
    let fake = Fake::at(RECORDED);
    for id in ["ncep_gefs05_ensemble_mean", "ncep_gefs05"] {
        fake.service().late.insert(id, 40);
    }
    let outlook = open_meteo(true).outlook(&fake.ports(), greenwich(), Some("GB"), fake.now()).await.unwrap();
    let ids: Vec<&str> = outlook.sources.iter().map(|s| s.id.as_ref()).collect();
    assert_eq!(ids, ["open-meteo", "ecmwf", "weathernext"]);
    assert_eq!((outlook.parts[4].systems, outlook.parts[4].includes_weathernext), (3, true));
}

#[tokio::test]
async fn what_failed_is_missing_and_not_made_up() {
    let fake = Fake::at(RECORDED);
    fake.fail(Kind::Rain, Fault::Timeout);
    let without_rain = outlook(&fake).await;
    assert_eq!(without_rain.missing, [Input::Rain]);
    assert!(without_rain.parts.iter().all(|p| p.rain.is_none() && p.wind_ms.is_some() && p.systems == 3));
    assert_eq!(fake.world.state().faults.len(), 1);

    // The gap is filled by a refresh, without paying for the rest again.
    fake.heal();
    fake.advance(2 * MINUTE);
    outlook(&fake).await;
    let job = fake.world.state().jobs.clone();
    assert_eq!(job, [Job::RefreshOutlook { cell: Cell::parse("51.50", "0").unwrap() }]);
    open_meteo(false).refresh(&fake.ports(), greenwich(), fake.now()).await.unwrap();
    assert_eq!(outlook(&fake).await.missing, []);
    assert_eq!([Kind::Means, Kind::Rain].map(|kind| fake.service().count(kind)), [1, 2]);

    let fake = Fake::at(RECORDED);
    fake.fail(Kind::Means, Fault::Timeout);
    let only_rain = outlook(&fake).await;
    assert_eq!(only_rain.missing, [Input::Temperature, Input::Wind, Input::Cloud, Input::Radiation]);
    assert_eq!(only_rain.sunshine.sources, []);
}

#[tokio::test]
async fn a_gap_in_one_hour_silences_that_system_for_that_part() {
    let fake = Fake::at(RECORDED);
    fake.edit(Kind::Means, |body| {
        // The hour from 14 to 15 today, in the first part.
        body["hourly"]["temperature_2m_ecmwf_ifs025_ensemble_mean"][14] = serde_json::Value::Null;
    });
    let outlook = outlook(&fake).await;
    assert_eq!([0, 1].map(|n| outlook.parts[n].systems), [2, 3]);
}

#[tokio::test]
async fn a_lost_run_time_only_costs_that_system() {
    let fake = Fake::at(RECORDED);
    let ports = fake.ports();
    fake.world.serve("https://ensemble-api.open-meteo.com/data/ncep_gefs05/", 404, "");
    let outlook = open_meteo(false).outlook(&ports, greenwich(), None, fake.now()).await.unwrap();
    assert_eq!(outlook.parts[4].systems, 2, "rain from two");
    assert_eq!(outlook.missing, []);
}

#[tokio::test]
async fn trouble_at_home_is_told_apart_from_nothing_stored() {
    let fake = Fake::at(RECORDED);
    outlook(&fake).await;
    // An unreadable cache must not send everybody to the provider.
    fake.world.state().cache_down = true;
    let failed = open_meteo(false).outlook(&fake.ports(), greenwich(), None, fake.now()).await;
    assert_eq!(failed.err(), Some(Error::Storage("cache")));
    assert_eq!(fake.service().data_requests(), 2);

    // Without the database or the queue there is no refresh, but there is an answer.
    fake.world.state().cache_down = false;
    fake.advance(11 * HOUR);
    fake.world.state().db_down = true;
    outlook(&fake).await;
    fake.world.state().db_down = false;
    fake.world.state().queue_down = true;
    outlook(&fake).await;
    fake.world.state().queue_down = false;
    outlook(&fake).await;
    assert_eq!(fake.world.state().jobs.len(), 1, "the failed one did not block the next");
}

/// The cell is all that anybody learns, and Open-Meteo only learns the quarter degree.
#[tokio::test]
async fn only_the_rounded_square_leaves_the_building() {
    let fake = Fake::at(RECORDED);
    let edinburgh_castle = Cell::parse("55.95", "-3.20").unwrap();
    open_meteo(true).outlook(&fake.ports(), edinburgh_castle, Some("GB"), fake.now()).await.unwrap();
    let said = fake.world.everything_said();
    assert!(said.contains("latitude=56.00&longitude=-3.25") && !said.contains("55.95"));
    fake.world.assert_no_strays();
}

/// Parts are in UTC, so nothing happens to them on the night the clocks change.
#[tokio::test]
async fn parts_do_not_move_with_the_clocks() {
    // 24 October 2026. The clocks go back in the UK on the 25th at 01:00 UTC.
    let fake = Fake::at(UnixTime::parse("2026-10-24T12:20:00Z").unwrap());
    let outlook = outlook(&fake).await;
    assert_eq!(outlook.parts.len(), 54);
    assert!(
        outlook.parts.iter().all(|p| p.window.from.0 % (6 * HOUR) == 0 && p.window.seconds() == 6 * HOUR)
    );
}
