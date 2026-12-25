use crate::fake::{Fake, Kind, RECORDED, greenwich, open_meteo};
use sl_core::{Between, Cell, Job, LicenceClass, OutlookSource, UnixTime, Versions, time::HOUR};

fn window(from_h: i64, to_h: i64) -> Between {
    let midnight = RECORDED.day_floor();
    Between::new(midnight.plus(from_h * HOUR), midnight.plus(to_h * HOUR))
}

async fn versions(fake: &Fake, window: Between) -> Option<Versions> {
    open_meteo(true).versions(&fake.ports(), greenwich(), window, fake.now()).await.unwrap()
}

/// With the rain already stored, as after somebody looked at the outlook.
async fn stored(now: UnixTime) -> Fake {
    let fake = Fake::at(now);
    open_meteo(true).outlook(&fake.ports(), greenwich(), Some("GB"), now).await.unwrap();
    fake
}

/// Boxing Day 19:00 to 01:00 lies in the steps from 18:00 and from midnight. Counted separately in Python from the
/// recording: in those steps 92 and 4 of the 133 members have at least 0.5 mm.
#[tokio::test]
async fn members_in_six_hour_steps_around_the_window() {
    let found = versions(&stored(RECORDED).await, window(43, 49)).await.unwrap();
    assert_eq!(found.covers, window(42, 54));
    assert_eq!((found.step_h, found.issued_at), (6, RECORDED.day_floor()));
    assert_eq!(found.members.len(), 51 + 51 + 31);
    assert!(found.members.iter().all(|m| m.len() == 2));
    let wet = |step: usize| found.members.iter().filter(|m| m[step].unwrap() >= 0.5).count();
    assert_eq!([0, 1].map(wet), [92, 4]);
    let ids: Vec<_> = found.sources.iter().map(|s| s.id.as_ref()).collect();
    assert_eq!(ids, ["open-meteo", "ecmwf", "noaa-gefs"]);
    assert!(found.sources.iter().all(|s| s.class == LicenceClass::Open));
}

#[tokio::test]
async fn a_late_system_takes_its_members_with_it() {
    let fake = Fake::at(RECORDED);
    fake.service().late.insert("ncep_gefs05", 40);
    open_meteo(true).outlook(&fake.ports(), greenwich(), Some("GB"), fake.now()).await.unwrap();
    let found = versions(&fake, window(43, 49)).await.unwrap();
    assert_eq!(found.members.len(), 102);
    assert_eq!(found.sources.len(), 2);

    // ECMWF's run from midnight ends after 360 hours. Beyond that only NOAA's has anything.
    let fake = stored(RECORDED).await;
    assert_eq!(versions(&fake, window(359, 360)).await.unwrap().members.len(), 133);
    assert_eq!(versions(&fake, window(359, 361)).await.unwrap().members.len(), 31);
}

/// At 20:00 NOAA's run from noon is out and ECMWF's is not. The members are as old as the oldest of them.
#[tokio::test]
async fn members_of_mixed_age_are_as_old_as_the_oldest() {
    let fake = stored(RECORDED.day_floor().plus(20 * HOUR)).await;
    let found = versions(&fake, window(43, 49)).await.unwrap();
    assert_eq!((found.members.len(), found.issued_at), (133, RECORDED.day_floor()));
}

#[tokio::test]
async fn hours_already_over_may_be_missing_and_later_ones_may_not() {
    let fake = stored(RECORDED).await;
    // The first six hours on record end at midnight today.
    let long = versions(&fake, window(-30, 20)).await.unwrap();
    assert_eq!(long.covers, window(-6, 24));
    assert!(long.members.iter().all(|m| m.len() == 5 && m.iter().all(Option::is_some)));

    assert_eq!(versions(&fake, window(300, 400)).await, None, "its end is unknown");
    assert_eq!(versions(&fake, window(-10, -5)).await, None, "over");
    assert_eq!(versions(&fake, window(30, 30)).await, None, "empty");
}

#[tokio::test]
async fn with_nothing_stored_it_queues_a_refresh_and_does_not_wait() {
    let fake = Fake::at(RECORDED);
    for _ in 0..5 {
        assert_eq!(versions(&fake, window(43, 49)).await, None);
    }
    assert_eq!(fake.service().asked.len(), 0);
    let cell = Cell::parse("51.50", "0").unwrap();
    assert_eq!(fake.world.state().jobs, [Job::RefreshOutlook { cell }]);
    // Even if the stand-in forecast is in use at the same place.
    open_meteo(true).near(&fake.ports(), greenwich(), fake.now()).await.unwrap();
    fake.advance(4 * HOUR);
    open_meteo(true).near(&fake.ports(), greenwich(), fake.now()).await.unwrap();
    open_meteo(true).refresh(&fake.ports(), cell, fake.now()).await.unwrap();
    assert!(versions(&fake, window(43, 49)).await.is_some());

    // A newer run should exist: the old one is served, and the next refresh is queued.
    let jobs = fake.world.state().jobs.len();
    fake.advance(8 * HOUR);
    assert!(versions(&fake, window(43, 49)).await.is_some());
    assert_eq!(fake.world.state().jobs.len(), jobs + 1);
}

#[tokio::test]
async fn far_away_and_long_ago_cost_nothing() {
    let fake = Fake::at(RECORDED);
    for (from, to) in [(-20, -10), (24 * 20, 24 * 20 + 3)] {
        assert_eq!(versions(&fake, window(from, to)).await, None);
    }
    assert_eq!(fake.world.state().jobs, []);
}

/// Their licence forbids mixing, and Google's terms forbid passing it on.
#[tokio::test]
async fn neither_the_met_office_nor_weathernext_is_asked_for_rain_or_the_outlook() {
    let fake = stored(RECORDED).await;
    versions(&fake, window(43, 49)).await.unwrap();
    let state = fake.world.state();
    assert!(state.requests.iter().all(|r| !r.url.contains("ukmo")));
    let with_google = state.requests.iter().filter(|r| r.url.contains("google") && r.url.contains("/v1/"));
    assert_eq!(with_google.count(), fake.service().count(Kind::WeatherNext));
}
