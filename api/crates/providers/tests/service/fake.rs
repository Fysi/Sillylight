//! Open-Meteo as it was on 25 December 2026, moved to any other day. The runs come out as late as they did then,
//! and the forecasts are the recorded ones with new dates.

use serde_json::{Value, json};
use sl_core::{
    Cell, Fault, Ports, UnixTime,
    ports::{ByteStream, Cache, HttpClient, HttpReply, HttpRequest},
    time::{DAY, HOUR},
};
use sl_providers::{OpenMeteo, Settings};
use sl_testkit::{World, reply};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Run,
    Means,
    Rain,
    WeatherNext,
    UkDetail,
    UkRain,
}

pub const DATA: [Kind; 5] = [Kind::Means, Kind::Rain, Kind::WeatherNext, Kind::UkDetail, Kind::UkRain];

type Answer = Box<dyn Fn(HttpReply) -> Result<HttpReply, Fault> + Send>;

#[derive(Default)]
pub struct Service {
    now: i64,
    /// Changes what is answered to a kind of request.
    twists: BTreeMap<Kind, Answer>,
    /// Every request, in order, with what it cost.
    pub asked: Vec<(Kind, f64)>,
    /// Hours by which the runs of a model are later than usual, by metadata id.
    pub late: BTreeMap<&'static str, i64>,
}

impl Service {
    pub fn count(&self, kind: Kind) -> usize {
        self.asked.iter().filter(|(k, _)| *k == kind).count()
    }

    pub fn data_requests(&self) -> usize {
        self.asked.iter().filter(|(k, _)| *k != Kind::Run).count()
    }

    pub fn units(&self) -> f64 {
        self.asked.iter().map(|(_, units)| units).sum()
    }
}

#[derive(Clone)]
pub struct Fake {
    pub world: World,
    service: Arc<Mutex<Service>>,
}

/// 25 December 2026, 12:20 UTC, when the recordings were made.
pub const RECORDED: UnixTime = UnixTime(1_798_201_200);

/// The Royal Observatory in Greenwich.
pub fn greenwich() -> Cell {
    Cell::parse("51.48", "0").unwrap()
}

pub fn open_meteo(weathernext: bool) -> OpenMeteo {
    OpenMeteo::new(Settings { weathernext, ..Settings::default() }).unwrap()
}

impl Fake {
    pub fn at(now: UnixTime) -> Self {
        let fake = Self { world: World::new(), service: Arc::default() };
        fake.set_now(now);
        let service = fake.service.clone();
        fake.world.on("https://ensemble-api.open-meteo.com/", move |request| {
            service.lock().unwrap().answer(&request.url)
        });
        fake
    }

    pub fn service(&self) -> MutexGuard<'_, Service> {
        self.service.lock().unwrap()
    }

    pub fn now(&self) -> UnixTime {
        UnixTime(self.service().now)
    }

    pub fn set_now(&self, now: UnixTime) {
        self.world.set_now(now);
        self.service().now = now.0;
    }

    pub fn advance(&self, secs: i64) {
        let later = self.now().plus(secs);
        self.set_now(later);
    }

    pub fn ports(&self) -> Ports {
        self.world.ports()
    }

    /// Ports whose HTTP client lets everybody else go first before it answers.
    pub fn slow_ports(&self) -> Ports {
        Ports { http: Box::new(Slow(self.world.clone())), ..self.world.ports() }
    }

    /// Ports whose cache can be read and not written.
    pub fn read_only_ports(&self) -> Ports {
        Ports { cache: Box::new(ReadOnly(self.world.clone())), ..self.world.ports() }
    }

    /// Ports whose cache shows what was written a minute later, as Workers KV may elsewhere in the world.
    pub fn lagging_ports(&self) -> Ports {
        Ports { cache: Box::new(Lagging(self.world.clone(), Mutex::default())), ..self.world.ports() }
    }

    pub fn twist(&self, kind: Kind, f: impl Fn(HttpReply) -> Result<HttpReply, Fault> + Send + 'static) {
        self.service().twists.insert(kind, Box::new(f));
    }

    /// Changes the JSON of one kind of answer.
    pub fn edit(&self, kind: Kind, f: impl Fn(&mut Value) + Send + 'static) {
        self.twist(kind, move |answer| {
            let mut body: Value = serde_json::from_slice(&answer.body).unwrap();
            f(&mut body);
            Ok(reply(200, body.to_string()))
        });
    }

    pub fn fail(&self, kind: Kind, fault: Fault) {
        self.twist(kind, move |_| Err(fault));
    }

    pub fn heal(&self) {
        self.service().twists.clear();
    }

    /// Everything stored except the private WeatherNext 3 rows.
    pub fn stored(&self) -> BTreeMap<String, bytes::Bytes> {
        let state = self.world.state();
        let open = state.cache.iter().filter(|(key, _)| !key.starts_with("weathernext/"));
        open.map(|(key, (body, _))| (key.clone(), body.clone())).collect()
    }

    pub fn private_rows(&self) -> usize {
        self.world.state().cache.keys().filter(|key| key.starts_with("weathernext/")).count()
    }
}

struct Slow(World);

#[async_trait::async_trait]
impl HttpClient for Slow {
    async fn send(&self, request: HttpRequest) -> Result<HttpReply, Fault> {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
        self.0.send(request).await
    }

    async fn stream(&self, request: HttpRequest) -> Result<(u16, Box<dyn ByteStream>), Fault> {
        self.0.stream(request).await
    }
}

struct ReadOnly(World);

#[async_trait::async_trait]
impl Cache for ReadOnly {
    async fn get(&self, key: &str) -> sl_core::Result<Option<bytes::Bytes>> {
        Cache::get(&self.0, key).await
    }

    async fn put(&self, _: &str, _: bytes::Bytes, _: u32) -> sl_core::Result<()> {
        Err(sl_core::Error::Storage("cache"))
    }

    async fn delete(&self, key: &str) -> sl_core::Result<()> {
        Cache::delete(&self.0, key).await
    }

    async fn list(&self, prefix: &str) -> sl_core::Result<Vec<String>> {
        Cache::list(&self.0, prefix).await
    }
}

/// The world, and for each key that was written: when it shows, and what was there before.
struct Lagging(World, Mutex<BTreeMap<String, (i64, Option<bytes::Bytes>)>>);

#[async_trait::async_trait]
impl Cache for Lagging {
    async fn get(&self, key: &str) -> sl_core::Result<Option<bytes::Bytes>> {
        let now_ms = self.0.state().now_ms;
        let before = self.1.lock().unwrap().get(key).filter(|(shows, _)| now_ms < *shows).cloned();
        match before {
            Some((_, before)) => Ok(before),
            None => Cache::get(&self.0, key).await,
        }
    }

    async fn put(&self, key: &str, value: bytes::Bytes, ttl_secs: u32) -> sl_core::Result<()> {
        let before = self.get(key).await?;
        let shows = self.0.state().now_ms + 60_000;
        self.1.lock().unwrap().insert(key.to_owned(), (shows, before));
        Cache::put(&self.0, key, value, ttl_secs).await
    }

    async fn delete(&self, key: &str) -> sl_core::Result<()> {
        Cache::delete(&self.0, key).await
    }

    async fn list(&self, prefix: &str) -> sl_core::Result<Vec<String>> {
        Cache::list(&self.0, prefix).await
    }
}

struct Recorded {
    id: &'static str,
    metadata_id: &'static str,
    metadata: &'static str,
    /// Every how many hours a long run starts, and how many hours it reaches.
    long_run: (i64, i64),
}

const MODELS: [Recorded; 9] = [
    Recorded {
        id: "ecmwf_ifs025_ensemble_mean",
        metadata_id: "ecmwf_ifs025_ensemble_mean",
        metadata: include_str!("../fixtures/run_ecmwf_ifs025_ensemble_mean.json"),
        long_run: (12, 360),
    },
    Recorded {
        id: "ecmwf_ifs025_ensemble",
        metadata_id: "ecmwf_ifs025_ensemble",
        metadata: include_str!("../fixtures/run_ecmwf_ifs025_ensemble.json"),
        long_run: (12, 360),
    },
    Recorded {
        id: "ecmwf_aifs025_ensemble_mean",
        metadata_id: "ecmwf_aifs025_ensemble_mean",
        metadata: include_str!("../fixtures/run_ecmwf_aifs025_ensemble_mean.json"),
        long_run: (12, 360),
    },
    Recorded {
        id: "ecmwf_aifs025_ensemble",
        metadata_id: "ecmwf_aifs025_ensemble",
        metadata: include_str!("../fixtures/run_ecmwf_aifs025_ensemble.json"),
        long_run: (12, 360),
    },
    Recorded {
        id: "ncep_gefs_ensemble_mean_seamless",
        metadata_id: "ncep_gefs05_ensemble_mean",
        metadata: include_str!("../fixtures/run_ncep_gefs05_ensemble_mean.json"),
        long_run: (6, 384),
    },
    Recorded {
        id: "ncep_gefs_seamless",
        metadata_id: "ncep_gefs05",
        metadata: include_str!("../fixtures/run_ncep_gefs05.json"),
        long_run: (6, 384),
    },
    Recorded {
        id: "google_weathernext3_ensemble_mean",
        metadata_id: "google_weathernext3_ensemble_mean",
        metadata: include_str!("../fixtures/run_google_weathernext3_ensemble_mean.json"),
        long_run: (6, 360),
    },
    Recorded {
        id: "ukmo_uk_ensemble_mean_2km",
        metadata_id: "ukmo_uk_ensemble_mean_2km",
        metadata: include_str!("../fixtures/run_ukmo_uk_ensemble_mean_2km.json"),
        long_run: (1, 126),
    },
    Recorded {
        id: "ukmo_global_ensemble_20km",
        metadata_id: "ukmo_global_ensemble_20km",
        metadata: include_str!("../fixtures/run_ukmo_global_ensemble_20km.json"),
        long_run: (6, 198),
    },
];

impl Service {
    fn answer(&mut self, url: &str) -> Result<HttpReply, Fault> {
        let (kind, answer) = match url.split_once("/data/") {
            Some((_, rest)) => (Kind::Run, self.run(rest.strip_suffix("/static/meta.json").unwrap())),
            None => self.forecast(url),
        };
        let units = match kind {
            // As the service charged for the recordings.
            Kind::Run => 0.0,
            Kind::Means => 1.928_571_3,
            Kind::Rain => 15.200_001,
            Kind::WeatherNext => 1.0,
            Kind::UkDetail => 1.6,
            Kind::UkRain => 1.8,
        };
        self.asked.push((kind, units));
        let answer = reply(200, answer.to_string());
        self.twists.get(&kind).map_or(Ok(answer.clone()), |twist| twist(answer))
    }

    /// The newest run that is out, when it came out, and the recorded metadata.
    fn newest(&self, metadata_id: &str) -> (i64, i64, Value) {
        let model = MODELS.iter().find(|m| m.metadata_id == metadata_id).unwrap();
        let recorded: Value = serde_json::from_str(model.metadata).unwrap();
        let of = |name: &str| recorded[name].as_i64().unwrap();
        let every = of("update_interval_seconds");
        let usual = of("last_run_availability_time") - of("last_run_initialisation_time");
        let takes = usual + self.late.get(metadata_id).copied().unwrap_or(0) * HOUR;
        let run = (self.now - takes).div_euclid(every) * every;
        (run, run + takes, recorded)
    }

    fn run(&self, metadata_id: &str) -> Value {
        let (run, out, mut body) = self.newest(metadata_id);
        body["last_run_initialisation_time"] = run.into();
        body["last_run_availability_time"] = out.into();
        body["last_run_modification_time"] = out.into();
        body
    }

    fn forecast(&self, url: &str) -> (Kind, Value) {
        let models = url.split("&models=").nth(1).unwrap().split('&').next().unwrap();
        let (kind, mut body) = match models {
            m if m.starts_with("ecmwf_ifs025_ensemble_mean,") => {
                (Kind::Means, serde_json::from_str(include_str!("../fixtures/means.json")).unwrap())
            }
            m if m.starts_with("ecmwf_ifs025_ensemble,") => {
                (Kind::Rain, serde_json::from_str(include_str!("../fixtures/rain.json")).unwrap())
            }
            "google_weathernext3_ensemble_mean" => (Kind::WeatherNext, invented_weathernext()),
            "ukmo_uk_ensemble_mean_2km" => {
                (Kind::UkDetail, serde_json::from_str(include_str!("../fixtures/uk_detail.json")).unwrap())
            }
            "ukmo_global_ensemble_20km" => {
                (Kind::UkRain, serde_json::from_str(include_str!("../fixtures/uk_rain.json")).unwrap())
            }
            other => panic!("nobody recorded {other}"),
        };
        self.move_to_today(models, body["hourly"].as_object_mut().unwrap());
        (kind, body)
    }

    /// New dates, and nothing beyond what the newest long run reaches.
    fn move_to_today(&self, models: &str, hourly: &mut serde_json::Map<String, Value>) {
        let recorded: Vec<i64> = serde_json::from_value(hourly["time"].take()).unwrap();
        let shift = self.now.div_euclid(DAY) * DAY - recorded[0];
        let times: Vec<i64> = recorded.iter().map(|time| time + shift).collect();
        let alone = !models.contains(',');
        for model in MODELS.iter().filter(|m| models.split(',').any(|asked| asked == m.id)) {
            let (every_h, reach_h) = model.long_run;
            let newest = self.newest(model.metadata_id).0;
            let last = newest.div_euclid(every_h * HOUR) * every_h * HOUR + reach_h * HOUR;
            let suffix = format!("_{}", model.id);
            for (_, column) in hourly.iter_mut().filter(|(name, _)| alone || name.ends_with(&suffix)) {
                for (value, time) in column.as_array_mut().into_iter().flatten().zip(&times) {
                    if *time > last {
                        *value = Value::Null;
                    }
                }
            }
        }
        hourly["time"] = json!(times);
    }
}

/// The value WeatherNext 3 is made to give for one column, by name. Every number is invented, and none of them
/// appears in the recordings, so that a leak can be seen.
pub const INVENTED: [(&str, &str, f64); 9] = [
    ("temperature_2m_p10", "°C", 13.57),
    ("temperature_2m_p90", "°C", 17.93),
    ("wind_speed_10m", "m/s", 21.37),
    ("cloud_cover", "%", 98.76),
    ("precipitation_p10", "mm", 7.531),
    ("precipitation_p25", "mm", 7.642),
    ("precipitation_p50", "mm", 7.753),
    ("precipitation_p75", "mm", 7.864),
    ("precipitation_p90", "mm", 7.975),
];

/// In the shape of a real answer.
fn invented_weathernext() -> Value {
    let mut units = json!({ "time": "unixtime" });
    let mut hourly = json!({ "time": (0..360).map(|n| 1_798_156_800 + n * HOUR).collect::<Vec<_>>() });
    for (name, unit, value) in INVENTED {
        units[name] = unit.into();
        hourly[name] = vec![value; 360].into();
    }
    json!({
        "latitude": 51.5, "longitude": 0.0, "generationtime_ms": 0.1, "utc_offset_seconds": 0, "timezone": "GMT",
        "timezone_abbreviation": "GMT", "elevation": 4.0, "hourly_units": units, "hourly": hourly,
    })
}
