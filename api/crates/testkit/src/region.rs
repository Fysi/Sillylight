use async_trait::async_trait;
use sl_core::{
    Between, Bounds, Cell, Error, ExactPin, FrostRecord, Hour, LicenceClass, LocalClock, NearForecast, Patch,
    PatchMaker, Phrasebook, Ports, Preview, Probability, RadarLook, RainOdds, Region, Result, Say, Scan,
    Site, Source, Spread, UnixTime, WarningStatus, Warnings,
    region::{Credited, Place, PlaceKind, RegionInfo},
    say::Context,
    scan::{PatchPoint, StandingOn, Survey},
    time::{HOUR, MINUTE},
};
use std::sync::atomic::{AtomicU32, Ordering};

/// A country that exists only in tests, in the sea south of Iceland. By default it has a forecast and nothing
/// else, so anything that works there needs nothing British.
#[derive(Default)]
pub struct Testland {
    /// The title of a warning that is in force.
    pub warning: Option<String>,
    /// The forecast files are gone.
    pub forecast_down: bool,
    /// Rain on the radar here, measured this many minutes ago.
    pub radar_minutes_ago: Option<i64>,
    /// Below freezing for the first time this season.
    pub first_frost: bool,
    pub scan: Option<TestScan>,
}

/// A laser scan of a place with a skyline of 10 degrees all round.
#[derive(Default)]
pub struct TestScan {
    /// How many more times to answer "being fetched".
    pub not_ready_for: AtomicU32,
}

static INFO: RegionInfo = RegionInfo {
    id: "xx",
    name: "Testland",
    bounds: Bounds { south: 40.0, west: -40.0, north: 45.0, east: -30.0 },
    time_zone: "Etc/GMT+2",
    default_locale: "en-x-test",
    warnings_url: "https://example.org/warnings",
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

/// Mild and dry, with rain likely from six to nine hours ahead.
pub(crate) fn mild_forecast(now: UnixTime) -> NearForecast {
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
            low_cloud: around(if wet { 0.7 } else { 0.1 }, 0.04),
            snow: Probability::clamped(0.0),
            lightning: Probability::clamped(0.0),
            visibility_m: around(20_000.0, 4_000.0),
            ..Hour::empty(now.hour_floor().plus(n * HOUR))
        }
    });
    NearForecast {
        site: Site { id: "tv1".into(), name: Some("Testville".into()), distance_km: 1.0, altitude_m: 5.0 },
        issued_at: now.hour_floor(),
        oldest_at: now.hour_floor(),
        calibrated: true,
        hours: hours.collect(),
        windows: Vec::new(),
        missing: Vec::new(),
        sources: vec![testland_source()],
    }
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

    /// Knows its capital, and one postcode.
    async fn find_places(&self, _: &Ports, text: &str) -> Result<Credited<Place>> {
        let place = |kind, centre| -> Result<Place> {
            Ok(Place { name: "Testville".into(), kind, cell: Cell::parse("42.5", "-35.5")?, centre })
        };
        let items = match text.to_ascii_lowercase().as_str() {
            "testville" => vec![place(PlaceKind::Settlement, None)?],
            "zz9 9zz" => vec![place(PlaceKind::Postcode, Some(ExactPin::new(42.5012, -35.4987)?))?],
            _ => Vec::new(),
        };
        Ok(Credited { items, sources: vec![testland_source()] })
    }

    async fn forecast(&self, _: &Ports, _: Cell, now: UnixTime) -> Result<NearForecast> {
        if self.forecast_down {
            return Err(Error::Storage("no forecast files"));
        }
        let mut forecast = mild_forecast(now);
        for hour in forecast.hours.iter_mut().filter(|_| self.first_frost) {
            hour.temp_c = around(-3.0, 1.0);
        }
        Ok(forecast)
    }

    async fn frost(&self, _: &Ports, _: Cell, _: UnixTime) -> Result<Option<FrostRecord>> {
        let sources = vec![Source { id: "testland-stations".into(), ..testland_source() }];
        Ok(Some(FrostRecord { seen: !self.first_frost, sources }))
    }

    async fn radar(&self, _: &Ports, _: Cell, now: UnixTime) -> Result<Option<RadarLook>> {
        let sources = || vec![Source { id: "testland-radar".into(), ..testland_source() }];
        Ok(self.radar_minutes_ago.map(|minutes| RadarLook {
            at: now.plus(-minutes * MINUTE),
            here_mm_h: Some(1.5),
            nearby: Vec::new(),
            sources: sources(),
        }))
    }

    async fn warnings(&self, _: &Ports, _: Cell, now: UnixTime) -> Warnings {
        Warnings {
            status: if self.warning.is_some() { WarningStatus::Active } else { WarningStatus::Clear },
            checked_at: Some(now),
            url: "https://example.org/warnings".into(),
            issuer: "Testland Weather".into(),
            active: self.warning.iter().cloned().collect(),
            active_until: self.warning.as_ref().map(|_| now.plus(12 * HOUR)),
            sources: vec![Source { id: "testland-warnings".into(), ..testland_source() }],
        }
    }

    /// Has no ensemble, and notes that somebody asked for one.
    async fn gather_versions(&self, ports: &Ports, _: Cell, _: Between, _: UnixTime) -> Result<()> {
        ports.telemetry.event("testland.gather", &[]);
        Ok(())
    }

    fn patch_maker(&self) -> Option<&dyn PatchMaker> {
        self.scan.as_ref().map(|scan| scan as &dyn PatchMaker)
    }
}

fn test_survey() -> Survey {
    Survey { id: "tl1".into(), name: "Testland survey".into(), flown: "2020".into(), cell_m: 1.0 }
}

#[async_trait]
impl PatchMaker for TestScan {
    async fn check(&self, _: &Ports, _: &ExactPin) -> Result<Scan<()>> {
        let waiting = |n: u32| n.checked_sub(1);
        let left = self.not_ready_for.fetch_update(Ordering::SeqCst, Ordering::SeqCst, waiting);
        Ok(if left.is_ok() { Scan::Preparing { retry_after_secs: 30 } } else { Scan::Ready(()) })
    }

    async fn preview(&self, _: &Ports, pin: &ExactPin) -> Result<Scan<Preview>> {
        let at = pin.expose();
        Ok(Scan::Ready(Preview {
            survey: test_survey(),
            sources: vec![testland_source()],
            width: 2,
            height: 2,
            cell_m: 1.0,
            heights_cm: vec![100, 200, 300, Preview::NO_DATA],
            ground_cm: vec![0; 4],
            base_m: 10.0,
            pin_col: 1.0,
            pin_row: 1.0,
            to_lat_lon: [at.lat, 0.0, -9e-6, at.lon, 1.2e-5, 0.0],
            grid_north_deg: 0.0,
            relief_png: Vec::new(),
        }))
    }

    async fn build(&self, ports: &Ports, _: &ExactPin, standing_on: StandingOn) -> Result<Scan<Patch>> {
        Ok(Scan::Ready(Patch {
            version: Patch::VERSION,
            made_at: ports.clock.now(),
            survey: test_survey(),
            sources: vec![testland_source()],
            standing_on,
            covered_by_m: None,
            coverage: 1.0,
            points: vec![PatchPoint {
                east_m: 0.0,
                north_m: 0.0,
                sky_view: 0.97,
                skyline_cdeg: vec![1000; Patch::BEARINGS],
            }],
        }))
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
