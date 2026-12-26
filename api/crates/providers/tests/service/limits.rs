use crate::fake::{Fake, Kind, RECORDED, greenwich, open_meteo};
use futures_util::future::join_all;
use sl_core::{
    Cell, Error, Fault, OutlookSource, Result,
    jobs::{Disposition, disposition},
    ports::{Caps, HttpReply},
    time::{DAY, HOUR, MINUTE},
};
use sl_providers::{OpenMeteo, Settings};
use sl_testkit::reply;

/// Different quarter-degree squares across the UK.
fn places(count: i32) -> Vec<Cell> {
    let lat = |n: i32| f64::from(n / 20).mul_add(0.25, 50.0);
    let lon = |n: i32| f64::from(n % 20).mul_add(0.25, -5.0);
    (0..count).map(|n| Cell::parse(&format!("{:.2}", lat(n)), &format!("{:.2}", lon(n))).unwrap()).collect()
}

async fn ask(fake: &Fake, cell: Cell) -> Result<()> {
    open_meteo(true).outlook(&fake.ports(), cell, Some("GB"), fake.now()).await.map(drop)
}

fn over_budget(answer: &Result<()>, what: &str) -> bool {
    matches!(answer, Err(Error::OverBudget { what: named, .. }) if *named == what)
}

/// In the proof, requests that overlapped went over the limit together, or crashed.
#[tokio::test]
async fn overlapping_requests_share_one_allowance() {
    let fake = Fake::at(RECORDED);
    let (source, ports) = (open_meteo(true), fake.slow_ports());
    let crowd = places(60).into_iter().map(|cell| source.outlook(&ports, cell, Some("GB"), fake.now()));
    let answers = join_all(crowd).await;
    let units = fake.service().units();
    // 300 a minute at 18.1 for each place.
    assert!((250.0..=300.01).contains(&units), "{units}");
    let served = answers.iter().filter(|a| a.is_ok()).count();
    assert!((14..=25).contains(&served), "{served}");
    let refused = |a: &&Result<_>| matches!(a, Err(Error::OverBudget { retry_after_secs: 1..=60, .. }));
    assert_eq!(answers.iter().filter(refused).count(), 60 - served);
}

#[tokio::test]
async fn new_places_and_units_have_a_daily_limit_and_known_places_go_on() {
    let fake = Fake::at(RECORDED.day_floor());
    let cells = places(140);
    let mut served = 0;
    for cell in &cells {
        // One every four minutes, so that the limits for a minute and an hour are not reached.
        match ask(&fake, *cell).await {
            Ok(()) => served += 1,
            refused => assert!(over_budget(&refused, "new places"), "{refused:?}"),
        }
        fake.advance(4 * MINUTE);
    }
    assert_eq!(served, 100);
    let spent = fake.service().units();
    assert!(spent < 5_000.0 && (spent - 100.0 * 18.13).abs() < 1.0, "{spent}");
    // The first place is still served, and the next day the others are too.
    ask(&fake, cells[0]).await.unwrap();
    fake.set_now(RECORDED.day_floor().plus(DAY));
    ask(&fake, cells[139]).await.unwrap();
}

/// Half of the free limits, which are 600 a minute, 5,000 an hour and 10,000 a day.
#[tokio::test]
async fn every_window_has_a_limit_of_its_own() {
    let no_limit = Caps::daily(f64::INFINITY);
    for (limit, window) in [(300.0, MINUTE), (2_500.0, HOUR), (5_000.0, DAY)] {
        // From the start of a day, so that the three windows end one after the other.
        let fake = Fake::at(RECORDED.day_floor());
        let ports = fake.ports();
        // A place costs 18.13. This leaves room for one and not for two.
        ports.db.spend("open-meteo", limit - 30.0, no_limit, fake.now()).await.unwrap();
        let [first, second] = [places(2)[0], places(2)[1]];
        // The shorter windows are full too, unless they have passed.
        let later = if window == MINUTE {
            0
        } else if window == HOUR {
            MINUTE
        } else {
            HOUR
        };
        fake.advance(later);
        ask(&fake, first).await.unwrap();
        assert!(over_budget(&ask(&fake, second).await, "Open-Meteo"), "{limit}");
        fake.set_now(RECORDED.day_floor().plus(window));
        ask(&fake, second).await.unwrap();
    }
}

/// Those who are turned away for this minute must not use up the day for everybody else.
#[tokio::test]
async fn a_rush_does_not_use_up_the_new_places() {
    let fake = Fake::at(RECORDED);
    let mut served = 0;
    for cell in places(140) {
        served += i32::from(ask(&fake, cell).await.is_ok());
    }
    assert_eq!(served, 16);
    let places = fake.ports().db.spent_today("open-meteo.new.outlook", fake.now()).await.unwrap();
    assert!((places - 16.0).abs() < 1e-9, "{places}");
}

#[tokio::test]
async fn an_outage_does_not_use_up_the_new_places() {
    let fake = Fake::at(RECORDED.day_floor().plus(HOUR));
    for kind in [Kind::Means, Kind::Rain, Kind::WeatherNext] {
        fake.fail(kind, Fault::Network);
    }
    for cell in places(140) {
        for _ in 0..5 {
            assert!(matches!(ask(&fake, cell).await, Err(Error::Upstream { .. })));
        }
        fake.advance(5 * MINUTE);
    }
    fake.heal();
    fake.advance(HOUR);
    ask(&fake, greenwich()).await.unwrap();
}

/// The proof asked every minute all day long, 1,440 times, after an answer had changed its shape.
#[tokio::test]
async fn an_answer_we_cannot_use_makes_us_wait_longer_and_longer() {
    type Broken = fn(HttpReply) -> Result<HttpReply, Fault>;
    let html: Broken = |_| Ok(reply(200, "<html>new and better</html>"));
    let unknown: Broken = |_| Ok(reply(400, &include_bytes!("../fixtures/err_unknown_variable.json")[..]));
    let huge: Broken = |_| Ok(reply(200, vec![b' '; 2_000_000]));
    let short: Broken = |answer| {
        let mut body: serde_json::Value = serde_json::from_slice(&answer.body).unwrap();
        for (_, column) in body["hourly"].as_object_mut().unwrap() {
            column.as_array_mut().unwrap().truncate(24);
        }
        Ok(reply(200, body.to_string()))
    };
    for (name, broken) in [("html", html), ("400", unknown), ("huge", huge), ("short", short)] {
        let fake = Fake::at(RECORDED.day_floor());
        fake.twist(Kind::Rain, broken);
        for _ in 0..DAY / (5 * MINUTE) {
            // Somebody asks every five minutes. The other half of the outlook still works.
            ask(&fake, greenwich()).await.unwrap();
            let _ = open_meteo(true).refresh(&fake.ports(), greenwich(), fake.now()).await;
            fake.advance(5 * MINUTE);
        }
        // After 10, 20, 40, 80, 160 and 320 minutes, then every six hours.
        let tries = fake.service().count(Kind::Rain);
        assert!((6..=9).contains(&tries), "{name}: {tries}");

        // One good answer and the slate is clean.
        fake.heal();
        fake.advance(6 * HOUR);
        open_meteo(true).refresh(&fake.ports(), greenwich(), fake.now()).await.unwrap();
        assert!(!fake.world.everything_said().contains("outlook.strikes"), "{name}");
    }
}

/// WeatherNext 3 alone cannot be shown, so it is not worth a new place or a unit while the others rest.
#[tokio::test]
async fn nothing_is_bought_that_could_not_be_shown() {
    let fake = Fake::at(RECORDED);
    for kind in [Kind::Means, Kind::Rain] {
        fake.twist(kind, |_| Ok(reply(400, "")));
    }
    for cell in places(20) {
        assert!(matches!(ask(&fake, cell).await, Err(Error::Upstream { .. })));
    }
    assert_eq!(fake.service().count(Kind::WeatherNext), 1, "with the first try of all three");
    let new = fake.ports().db.spent_today("open-meteo.new.outlook", fake.now()).await.unwrap();
    assert!((new - 1.0).abs() < 1e-9, "{new}");
}

/// When a dozen requests are under way as the line drops, that is one failure and not twelve in a row.
#[tokio::test]
async fn a_short_break_is_one_failure_however_many_notice() {
    let fake = Fake::at(RECORDED);
    for kind in [Kind::Means, Kind::Rain, Kind::WeatherNext] {
        fake.fail(kind, Fault::Network);
    }
    let (source, ports) = (open_meteo(true), fake.slow_ports());
    let crowd = places(12).into_iter().map(|cell| source.outlook(&ports, cell, Some("GB"), fake.now()));
    assert!(join_all(crowd).await.iter().all(Result::is_err));
    assert!(fake.service().data_requests() > 30);
    fake.heal();
    fake.advance(MINUTE);
    ask(&fake, greenwich()).await.unwrap();
}

/// The pauses are 1, 2, 4, 8 and 16 minutes, so the sixth failure comes after 31.
#[tokio::test]
async fn failures_in_a_row_are_counted_until_it_works_or_nobody_asks() {
    let fake = Fake::at(RECORDED);
    for kind in [Kind::Means, Kind::Rain, Kind::WeatherNext] {
        fake.fail(kind, Fault::Network);
    }
    let source = open_meteo(true);
    let count = async || source.failures_in_a_row(&fake.ports(), fake.now()).await.unwrap();
    assert_eq!(count().await, 0);
    for minute in 0..32 {
        assert!(ask(&fake, greenwich()).await.is_err());
        let expected = [0, 1, 3, 7, 15, 31].iter().filter(|failed_at| **failed_at <= minute).count();
        assert_eq!(count().await, u32::try_from(expected).unwrap(), "{minute}");
        fake.advance(MINUTE);
    }
    fake.advance(DAY);
    assert_eq!(count().await, 0, "what failed a day ago says nothing about now");
    assert!(ask(&fake, greenwich()).await.is_err());
    assert_eq!(count().await, 7);
    fake.heal();
    fake.advance(HOUR);
    ask(&fake, greenwich()).await.unwrap();
    assert_eq!(count().await, 0);
}

/// Workers KV has a daily limit of its own. Without a pause, every caller would pay for the same forecast again.
#[tokio::test]
async fn when_nothing_can_be_stored_not_everybody_pays() {
    let fake = Fake::at(RECORDED);
    let (source, ports) = (open_meteo(true), fake.read_only_ports());
    let mut served = 0;
    for _ in 0..70 {
        served += i32::from(source.outlook(&ports, greenwich(), Some("GB"), fake.now()).await.is_ok());
        fake.advance(10 * MINUTE);
    }
    // At 0, 10, 30, 70, 150 and 310 minutes, and at 630.
    assert_eq!((served, fake.service().count(Kind::Rain)), (7, 7));
}

/// Workers KV may show a new row a minute late. Whoever comes in that minute must not buy it again, even when one of
/// the three requests is in trouble.
#[tokio::test]
async fn a_row_that_shows_late_is_not_paid_for_again() {
    for healthy in [true, false] {
        let fake = Fake::at(RECORDED);
        if !healthy {
            fake.twist(Kind::WeatherNext, |_| Ok(reply(400, "")));
        }
        let (source, ports) = (open_meteo(true), fake.lagging_ports());
        let mut served = 0;
        for _ in 0..40 {
            served += i32::from(source.outlook(&ports, greenwich(), Some("GB"), fake.now()).await.is_ok());
            fake.advance(3);
        }
        assert_eq!([Kind::Means, Kind::Rain].map(|kind| fake.service().count(kind)), [1, 1], "{healthy}");
        assert_eq!(served, 1 + 20, "the first one and everybody in the second minute");
        let new = ports.db.spent_today("open-meteo.new.outlook", fake.now()).await.unwrap();
        assert!((new - 1.0).abs() < 1e-9, "{new}");
    }
}

/// The queue delivers the message at once, while the rows of the first fetch are still on their way.
#[tokio::test]
async fn what_failed_at_first_is_there_minutes_later_and_the_rest_is_not_paid_for_again() {
    let fake = Fake::at(RECORDED);
    let (source, ports) = (open_meteo(false), fake.lagging_ports());
    fake.fail(Kind::Rain, Fault::Timeout);
    source.outlook(&ports, greenwich(), None, fake.now()).await.unwrap();
    fake.heal();
    let started = fake.now();
    for attempt in 1.. {
        match disposition(&source.refresh(&ports, greenwich(), fake.now()).await, attempt) {
            Disposition::Ack => break,
            Disposition::Retry { delay_secs } => fake.advance(i64::from(delay_secs)),
        }
    }
    assert!(fake.now().since(started) <= 5 * MINUTE);
    fake.advance(MINUTE);
    let outlook = source.outlook(&ports, greenwich(), None, fake.now()).await.unwrap();
    assert_eq!(outlook.missing, []);
    assert_eq!([Kind::Means, Kind::Rain].map(|kind| fake.service().count(kind)), [1, 2]);
}

#[tokio::test]
async fn an_outage_is_tried_again_sooner() {
    for fault in [Fault::Timeout, Fault::Network] {
        let fake = Fake::at(RECORDED);
        for kind in [Kind::Means, Kind::Rain, Kind::WeatherNext] {
            fake.fail(kind, fault);
        }
        assert_eq!(ask(&fake, greenwich()).await, Err(Error::upstream("open-meteo", fault)));
        // Everyone else is told how long to wait, and nobody bothers the provider.
        for cell in places(10) {
            let limited = Fault::Limited { retry_after_secs: Some(60) };
            assert_eq!(ask(&fake, cell).await, Err(Error::upstream("open-meteo", limited)));
        }
        assert_eq!(fake.service().data_requests(), 3);
        fake.heal();
        fake.advance(MINUTE);
        ask(&fake, greenwich()).await.unwrap();
    }
}

fn limited(status: u16, retry_after: Option<&str>) -> HttpReply {
    let headers = retry_after.map(|secs| ("retry-after".to_owned(), secs.to_owned())).into_iter().collect();
    HttpReply { headers, ..reply(status, &include_bytes!("../fixtures/err_429_daily.json")[..]) }
}

/// The recorded refusal said `Retry-After: 49628`.
#[tokio::test]
async fn when_they_say_wait_we_wait_that_long_for_everything() {
    let cases = [
        (429, Some("49628"), 49_628),
        (503, Some("120"), 120),
        (429, None, 15 * MINUTE),
        (429, Some("soon"), 15 * MINUTE),
        (429, Some("0"), MINUTE),
        (429, Some("4000000000"), DAY),
    ];
    for (status, retry_after, secs) in cases {
        let fake = Fake::at(RECORDED);
        fake.twist(Kind::Rain, move |_| Ok(limited(status, retry_after)));
        // What came together with the refusal is still of use.
        ask(&fake, greenwich()).await.unwrap();
        fake.heal();
        let before = fake.service().asked.len();
        fake.advance(secs - 1);
        for cell in places(5) {
            assert!(over_budget(&ask(&fake, cell).await, "Open-Meteo"));
            assert!(open_meteo(true).near(&fake.ports(), cell, fake.now()).await.is_err());
        }
        assert_eq!(fake.service().asked.len(), before, "{status} {retry_after:?}: not even for run times");
        fake.advance(1);
        ask(&fake, places(1)[0]).await.unwrap();
    }
}

/// The next one to look queues another job every half hour. With one request broken for good, twelve places had left
/// 466 of them waiting and 1,729 given up on after six days.
#[tokio::test]
async fn a_job_gives_up_when_the_wait_is_longer_than_until_the_next_one() {
    let refresh = async |fake: &Fake| open_meteo(true).refresh(&fake.ports(), greenwich(), fake.now()).await;
    for (wait, gives_up) in [("120", false), ("1799", false), ("1800", true), ("49628", true)] {
        let fake = Fake::at(RECORDED);
        fake.twist(Kind::Rain, move |_| Ok(limited(429, Some(wait))));
        assert_eq!(refresh(&fake).await.is_ok(), gives_up, "{wait}: as the refusal arrives");
        assert_eq!(refresh(&fake).await.is_ok(), gives_up, "{wait}: while it lasts");
    }

    let fake = Fake::at(RECORDED);
    fake.twist(Kind::WeatherNext, |_| Ok(reply(400, "")));
    let mut outcomes = Vec::new();
    for _ in 0..4 {
        // Once to try, and once while it rests: for 10, 20, 40 and 80 minutes.
        let _ = refresh(&fake).await;
        fake.advance(5 * MINUTE);
        outcomes.push(refresh(&fake).await.is_ok());
        fake.advance(2 * HOUR);
    }
    assert_eq!(outcomes, [false, false, true, true]);
}

#[tokio::test]
async fn trouble_with_run_times_costs_nothing_and_never_loops() {
    let fake = Fake::at(RECORDED);
    fake.twist(Kind::Run, |_| Ok(reply(200, "{}")));
    for _ in 0..60 {
        assert!(matches!(ask(&fake, greenwich()).await, Err(Error::Upstream { .. })));
        fake.advance(MINUTE);
    }
    assert_eq!(fake.service().data_requests(), 0);
    // Seven models, tried at 0, 10 and 30 minutes.
    assert_eq!(fake.service().count(Kind::Run), 21);
}

/// A connection that drops now and then is not a row of failures, however many weeks it goes on for.
#[tokio::test]
async fn trouble_with_run_times_is_forgotten_once_it_is_over() {
    let fake = Fake::at(RECORDED);
    for cell in places(8) {
        fake.fail(Kind::Run, Fault::Network);
        assert!(ask(&fake, cell).await.is_err());
        fake.heal();
        fake.advance(MINUTE);
        ask(&fake, cell).await.unwrap();
        fake.advance(6 * HOUR);
    }
}

/// `ecmwf_ifs025_ensemble` and `ecmwf_ifs025_ensemble_mean` are two models. News of one says nothing of the other.
#[tokio::test]
async fn one_models_run_time_does_not_excuse_another() {
    let fake = Fake::at(RECORDED);
    let broken = "https://ensemble-api.open-meteo.com/data/ecmwf_ifs025_ensemble_mean/";
    fake.world.serve(broken, 200, "{}");
    for cell in places(DAY as i32 / (15 * MINUTE) as i32) {
        ask(&fake, cell).await.unwrap();
        fake.advance(15 * MINUTE);
    }
    let tries = fake.world.state().requests.iter().filter(|r| r.url.starts_with(broken)).count();
    // Every quarter of an hour at first, then after 20, 40, 80, 160 and 320 minutes and every six hours.
    assert!((6..=9).contains(&tries), "{tries}");
}

/// Nothing may hang, and nothing may fill the memory.
#[tokio::test]
async fn every_request_has_a_time_limit_and_a_size_limit() {
    let fake = Fake::at(RECORDED);
    ask(&fake, greenwich()).await.unwrap();
    open_meteo(true).near(&fake.ports(), greenwich(), fake.now()).await.unwrap();
    let state = fake.world.state();
    assert!(state.requests.len() > 10);
    assert!(state.requests.iter().all(|r| r.timeout_ms <= 10_000 && r.max_bytes <= 1024 * 1024));
}

#[tokio::test]
async fn run_times_are_shared_by_every_place() {
    let fake = Fake::at(RECORDED);
    for cell in places(5) {
        ask(&fake, cell).await.unwrap();
    }
    assert_eq!(fake.service().count(Kind::Run), 7);
}

#[tokio::test]
async fn old_rows_are_cleared_out() {
    let fake = Fake::at(RECORDED);
    fake.fail(Kind::Rain, Fault::Timeout);
    ask(&fake, greenwich()).await.unwrap();
    fake.advance(MINUTE);
    ask(&fake, greenwich()).await.unwrap();
    let rows = |fake: &Fake| fake.world.state().db.states.len();
    assert_eq!(rows(&fake), 2, "one failure and one refresh");
    let plan = async |fake: &Fake| open_meteo(true).plan_jobs(&fake.ports(), fake.now()).await.unwrap();
    fake.advance(DAY);
    assert_eq!((plan(&fake).await, rows(&fake)), (Vec::new(), 2));
    fake.advance(DAY + 1);
    assert_eq!((plan(&fake).await, rows(&fake)), (Vec::new(), 0));
}

#[tokio::test]
async fn half_a_configuration_asks_nobody() {
    let host = "customer-ensemble-api.open-meteo.com";
    for (host, key) in [
        (Some(host), None),
        (None, Some("abc")),
        (Some(host), Some("")),
        (Some(host), Some("a&b=c")),
        (Some("ensemble-api.open-meteo.com"), Some("abc")),
        (Some("open-meteo.com.example.org"), Some("abc")),
        (Some("evil.example/x.open-meteo.com"), Some("abc")),
        (Some("https://customer-ensemble-api.open-meteo.com"), Some("abc")),
    ] {
        let fake = Fake::at(RECORDED);
        let settings = Settings { host: host.map(Into::into), key: key.map(Into::into), weathernext: false };
        let refused =
            OpenMeteo::new(settings).outlook(&fake.ports(), greenwich(), Some("GB"), fake.now()).await;
        let refused = refused.map(drop);
        assert!(matches!(refused, Err(Error::Internal(_))), "{host:?} {key:?}");
        assert!(!format!("{refused:?}").contains("abc"));
        assert!(fake.service().asked.is_empty());
    }
}

#[tokio::test]
async fn the_key_goes_to_its_own_host_and_nowhere_else() {
    let fake = Fake::at(RECORDED);
    let host = "customer-ensemble-api.open-meteo.com";
    let settings = Settings { host: Some(host.into()), key: Some("sesame-1234".into()), weathernext: true };
    let source = OpenMeteo::new(settings);
    fake.world.on(&format!("https://{host}/v1/"), |_| Err(Fault::Timeout));
    fake.world.on(&format!("https://{host}/data/"), |_| {
        Ok(reply(200, include_str!("../fixtures/run_ecmwf_ifs025_ensemble.json")))
    });
    assert!(source.outlook(&fake.ports(), greenwich(), Some("GB"), fake.now()).await.is_err());
    assert!(fake.service().asked.is_empty(), "the free host is left alone");
    let said = fake.world.everything_said();
    let with_key: Vec<&str> = said.lines().filter(|line| line.contains("sesame")).collect();
    assert_eq!(with_key.len(), 3);
    assert!(with_key.iter().all(|line| line.starts_with(&format!("http https://{host}/v1/ensemble?"))));
}
