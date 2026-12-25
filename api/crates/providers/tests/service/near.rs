use crate::fake::{Fake, Kind, RECORDED, greenwich, open_meteo};
use sl_core::{
    Cell, Error, Fault, Input, Job, LicenceClass, NearForecast, OutlookSource, Spread,
    time::{DAY, HOUR},
};

async fn near(fake: &Fake) -> NearForecast {
    open_meteo(true).near(&fake.ports(), greenwich(), fake.now()).await.unwrap()
}

fn close(spread: Option<Spread>, [p10, p50, p90]: [f32; 3]) {
    let s = spread.unwrap();
    let off = [s.p10 - p10, s.p50 - p50, s.p90 - p90].map(f32::abs);
    assert!(off.iter().all(|off| *off < 0.01), "{s:?}");
    assert!(s.p10 <= s.p25 && s.p25 <= s.p50 && s.p50 <= s.p75 && s.p75 <= s.p90);
}

/// Hour 40 of the recording, 26 December 16:00 UTC, read by eye: 11.4 °C ± 0.5, wind 8.2 m/s ± 0.5 from 251°,
/// humidity 82% ± 1, cloud 100% ± 0, low cloud 97% ± 6, visibility 18,960 m ± 4,180, 1016.4 hPa. An hour later gusts
/// are 12.0 m/s ± 3.0, 16 of 18 members have at least 0.1 mm and 13 have 0.5. The 90th percentile is 1.2816 standard
/// deviations out.
#[tokio::test]
async fn an_hour_reads_as_recorded() {
    let near = near(&Fake::at(RECORDED)).await;
    assert_eq!(near.hours[0].at, RECORDED.hour_floor());
    let hour = &near.hours[28];
    assert_eq!(hour.at, RECORDED.day_floor().plus(40 * HOUR));
    close(hour.temp_c, [10.759, 11.4, 12.041]);
    close(hour.wind_ms, [7.559, 8.2, 8.841]);
    close(hour.gust_ms, [8.155, 12.0, 15.845]);
    close(hour.humidity, [0.807, 0.82, 0.833]);
    close(hour.cloud, [1.0, 1.0, 1.0]);
    close(hour.low_cloud, [0.893, 0.97, 1.0]);
    let visibility = hour.visibility_m.unwrap();
    assert!((visibility.p10 - 13_603.0).abs() < 1.0 && (visibility.p50 - 18_960.0).abs() < 1.0);
    assert_eq!((hour.wind_from_deg, hour.pressure_hpa), (Some(251.0), Some(1016.4)));

    let rain = hour.rain.as_ref().unwrap();
    let odds = |mm: f32| rain.curve().iter().find(|(min, _)| *min == mm).unwrap().1;
    assert!((odds(0.1) - 16.0 / 18.0).abs() < 1e-6 && (odds(0.5) - 13.0 / 18.0).abs() < 1e-6);
}

#[tokio::test]
async fn it_says_what_it_is() {
    let near = near(&Fake::at(RECORDED)).await;
    assert!(!near.calibrated && near.windows.is_empty());
    // From 12:00 today to the end of the run, 30 December 14:00.
    assert_eq!(near.hours.len(), 123);
    assert_eq!(near.issued_at, RECORDED.day_floor().plus(8 * HOUR));
    assert_eq!(near.oldest_at, RECORDED.day_floor(), "the global model behind the rain is older");
    assert_eq!(near.missing, [Input::FeelsLike, Input::Snow, Input::Lightning, Input::Uv]);
    let classes: Vec<_> = near.sources.iter().map(|s| (s.id.as_ref(), s.class)).collect();
    let expected = [("open-meteo", LicenceClass::Open), ("met-office-ensemble", LicenceClass::ShareAlike)];
    assert_eq!(classes, expected);
    // From the cell to the grid point in the answer, worked out separately in Python.
    assert!((near.site.distance_km - 3.291).abs() < 0.001 && near.site.altitude_m == 4.0);
}

#[tokio::test]
async fn it_is_only_fetched_when_asked_for() {
    let fake = Fake::at(RECORDED);
    open_meteo(true).outlook(&fake.ports(), greenwich(), Some("GB"), fake.now()).await.unwrap();
    let uk = |fake: &Fake| [Kind::UkDetail, Kind::UkRain].map(|kind| fake.service().count(kind));
    assert_eq!(uk(&fake), [0, 0]);
    near(&fake).await;
    near(&fake).await;
    assert_eq!(uk(&fake), [1, 1]);
}

#[tokio::test]
async fn it_is_refreshed_every_three_hours_while_somebody_looks() {
    let fake = Fake::at(RECORDED);
    near(&fake).await;
    // 08:00 plus three hours comes out at 15:02 and is on every server at 15:15.
    fake.advance(2 * HOUR);
    near(&fake).await;
    assert_eq!(fake.world.state().jobs, []);
    fake.advance(HOUR);
    near(&fake).await;
    let cell = Cell::parse("51.50", "0").unwrap();
    assert_eq!(fake.world.state().jobs, [Job::RefreshOutlook { cell }]);

    // The message does not say which product. Nobody asked for the outlook here, so nobody pays for one.
    open_meteo(true).refresh(&fake.ports(), cell, fake.now()).await.unwrap();
    assert_eq!(near(&fake).await.issued_at, RECORDED.day_floor().plus(11 * HOUR));
    let counts = [Kind::UkDetail, Kind::UkRain, Kind::Means, Kind::Rain].map(|k| fake.service().count(k));
    assert_eq!(counts, [2, 1, 0, 0]);

    // Nobody looks for a day. A message that arrives late fetches nothing.
    fake.advance(DAY);
    open_meteo(true).refresh(&fake.ports(), cell, fake.now()).await.unwrap();
    assert_eq!(fake.service().data_requests(), 3);
}

#[tokio::test]
async fn it_works_without_rain_but_not_with_rain_alone() {
    let fake = Fake::at(RECORDED);
    fake.fail(Kind::UkRain, Fault::Timeout);
    let dry = near(&fake).await;
    assert!(dry.hours.iter().all(|h| h.rain.is_none()) && dry.missing.contains(&Input::Rain));
    assert_eq!(dry.oldest_at, dry.issued_at);

    let fake = Fake::at(RECORDED);
    fake.fail(Kind::UkDetail, Fault::Timeout);
    let nothing = open_meteo(true).near(&fake.ports(), greenwich(), fake.now()).await;
    assert_eq!(nothing.err(), Some(Error::upstream("open-meteo", Fault::Timeout)));
}
