use async_trait::async_trait;
use sl_core::{
    Bounds, Cell, Error, Hour, LicenceClass, LocalClock, NearForecast, Phrasebook, Ports, RainOdds, Region,
    Result, Say, Site, Source, Spread, UnixTime, WarningStatus, Warnings,
    region::{Place, PlaceKind, RegionInfo},
    say::Context,
    time::HOUR,
};

/// A country that exists only in tests, in the sea south of Iceland. It has a forecast and nothing else, so
/// anything that works there needs nothing British.
pub struct Testland;

static INFO: RegionInfo = RegionInfo {
    id: "xx",
    name: "Testland",
    bounds: Bounds { south: 40.0, west: -40.0, north: 45.0, east: -30.0 },
    time_zone: "Etc/GMT+2",
    default_locale: "en-x-test",
};

pub fn testland_source() -> Source {
    Source {
        id: "testland".into(),
        name: "Testland Weather Office".into(),
        credit: "Made up for tests".into(),
        licence: "CC0-1.0".into(),
        licence_url: "https://creativecommons.org/publicdomain/zero/1.0/".into(),
        url: "https://example.org/".into(),
        class: LicenceClass::Open,
        modified: false,
    }
}

fn around(middle: f32, width: f32) -> Option<Spread> {
    Some(Spread {
        p10: middle - width,
        p25: middle - width / 2.0,
        p50: middle,
        p75: middle + width / 2.0,
        p90: middle + width,
    })
}

impl LocalClock for Testland {
    fn offset_secs(&self, _: UnixTime) -> i64 {
        -2 * HOUR
    }
}

#[async_trait]
impl Region for Testland {
    fn info(&self) -> &RegionInfo {
        &INFO
    }

    async fn find_places(&self, _: &Ports, text: &str) -> Result<Vec<Place>> {
        let capital = Place {
            name: "Testville".into(),
            kind: PlaceKind::Settlement,
            cell: Cell::parse("42.5", "-35.5")?,
        };
        Ok(if text.eq_ignore_ascii_case("testville") { vec![capital] } else { Vec::new() })
    }

    /// Mild and dry, with rain likely from six to nine hours ahead.
    async fn forecast(&self, _: &Ports, cell: Cell, now: UnixTime) -> Result<NearForecast> {
        if !INFO.bounds.contains(cell.centre()) {
            return Err(Error::NotFound);
        }
        let hours = (0..48).map(|n| {
            let wet = (6..9).contains(&n);
            let p = if wet { 0.8 } else { 0.03 };
            Hour {
                temp_c: around(10.0, 1.0),
                feels_c: around(8.0, 1.0),
                rain: RainOdds::new(1, vec![(0.1, p), (0.25, p), (1.0, p / 2.0), (4.0, 0.0)]),
                wind_ms: around(4.0, 1.0),
                gust_ms: around(7.0, 1.5),
                wind_from_deg: Some(240.0),
                humidity: around(0.7, 0.05),
                cloud: around(if wet { 0.9 } else { 0.4 }, 0.08),
                ..Hour::empty(now.hour_floor().plus(n * HOUR))
            }
        });
        Ok(NearForecast {
            site: Site {
                id: "tv1".into(),
                name: Some("Testville".into()),
                distance_km: 1.0,
                altitude_m: 5.0,
            },
            issued_at: now.hour_floor(),
            oldest_at: now.hour_floor(),
            calibrated: true,
            hours: hours.collect(),
            windows: Vec::new(),
            missing: Vec::new(),
            sources: vec![testland_source()],
        })
    }

    async fn warnings(&self, _: &Ports, _: Cell, now: UnixTime) -> Result<Warnings> {
        Ok(Warnings {
            status: WarningStatus::Clear,
            checked_at: Some(now),
            url: "https://example.org/warnings".into(),
            active: Vec::new(),
        })
    }
}

/// Words for tests: the fact's debug form, with one joke.
pub struct TestlandWords;

impl Phrasebook for TestlandWords {
    fn locale(&self) -> &'static str {
        "en-x-test"
    }

    fn plain(&self, say: &Say, _: &Context<'_>) -> String {
        format!("{say:?}")
    }

    fn witty(&self, say: &Say, _: &Context<'_>) -> Vec<String> {
        vec![format!("{say:?} Ha."); 14]
    }
}
