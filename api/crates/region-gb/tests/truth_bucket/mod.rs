//! The Met Office's station and radar buckets, with a clock: what is not published yet cannot be seen.
//!
//! Stations come from a recording of six of them, 08:00 to 20:00 UTC on 24 December 2026, moved by whole days to stand
//! for other days. Radar is one recorded frame with its time changed to the one asked for.

#![allow(dead_code)] // Each test binary uses part of this.

use crate::spot_bucket::{Bucket as SpotBucket, fixture};
use sl_core::{
    Cell, Error, Fault, LatLon, Region, Result, UnixTime,
    ports::HttpReply,
    time::{DAY, HOUR, MINUTE},
};
use sl_region_gb::Gb;
use sl_testkit::{World, reply};
use std::{
    collections::BTreeMap,
    fmt::Write,
    sync::{Arc, Mutex},
};

type Shared<T> = Arc<Mutex<T>>;
type Trouble = Box<dyn Fn(&str) -> Option<Result<HttpReply, Fault>> + Send>;

/// When the recorded forecasts for 25 December were complete.
pub const EVENING_BEFORE: &str = "20261224T2000Z";
/// The day after the recorded one, for which there is a recorded forecast.
pub const DAY_ZERO: &str = "2026-12-25";
/// Frames come out this long after the moment they show. The median of 1,405 real ones.
const RADAR_DELAY: i64 = 340;

pub fn t(text: &str) -> UnixTime {
    UnixTime::parse(text).unwrap()
}

pub fn cell(lat: f64, lon: f64) -> Cell {
    Cell::containing(LatLon { lat, lon })
}

/// A file in the station bucket.
#[derive(Clone)]
pub struct File {
    pub key: String,
    pub published: UnixTime,
    /// With its line of column names.
    pub lines: Vec<String>,
}

/// The United Kingdom with everything it reads from outside.
pub struct Uk {
    pub world: World,
    pub spot: SpotBucket,
    pub files: Shared<Vec<File>>,
    /// Quarter hours for which there is no frame.
    pub no_radar: Shared<Vec<UnixTime>>,
    trouble: Shared<Trouble>,
    clock: Shared<UnixTime>,
}

impl Uk {
    /// Forecast sites are loaded and nothing else.
    pub async fn new() -> Self {
        let world = World::new();
        let uk = Self {
            spot: SpotBucket::open(&world),
            files: Shared::default(),
            no_radar: Shared::default(),
            trouble: Arc::new(Mutex::new(Box::new(|_| None))),
            clock: Arc::new(Mutex::new(UnixTime(0))),
            world,
        };
        uk.open_stations();
        uk.open_radar();
        uk.set_clock(t(crate::spot_bucket::NOW));
        uk.run(serde_json::json!({ "spot": { "list": "all" } })).await.unwrap();
        let queued = std::mem::take(&mut uk.world.state().jobs);
        let mut jobs = queued.into_iter().map(|job| match job {
            sl_core::Job::Region { job, .. } => job,
            other => panic!("{other:?}"),
        });
        let sites = jobs.find(|job| job["spot"]["load"]["param"] == "temperature_at_screen_level").unwrap();
        uk.run(sites).await.unwrap();
        uk
    }

    /// With the forecast for [`DAY_ZERO`] archived at this moment.
    pub async fn with_forecast(archived_at: &str) -> Self {
        let uk = Self::new().await;
        uk.set_clock(t(archived_at));
        uk.run(serde_json::json!({ "spot": "archive" })).await.unwrap();
        uk.world.state().faults.clear(); // Older evenings are not in the recording.
        uk
    }

    pub fn now(&self) -> UnixTime {
        *self.clock.lock().unwrap()
    }

    pub fn set_clock(&self, now: UnixTime) {
        self.world.set_now(now);
        *self.clock.lock().unwrap() = now;
    }

    pub async fn run(&self, job: serde_json::Value) -> Result<()> {
        Gb::default().run_job(&self.world.ports(), job, self.now()).await
    }

    /// What this part of the country wants done now.
    pub async fn planned(&self) -> Vec<serde_json::Value> {
        let jobs = Gb::default().plan_jobs(&self.world.ports(), self.now()).await.unwrap();
        jobs.into_iter().filter(|job| job.get("truth").is_some()).collect()
    }

    /// Plans and runs until nothing more can be done at this moment. Returns the errors.
    pub async fn catch_up(&self, now: UnixTime) -> Vec<Error> {
        self.set_clock(now);
        let (mut errors, mut before) = (Vec::new(), Vec::new());
        loop {
            let jobs = self.planned().await;
            if jobs.is_empty() || jobs == before {
                return errors;
            }
            for job in &jobs {
                errors.extend(self.run(job.clone()).await.err());
            }
            before = jobs;
        }
    }

    /// From now on, `answer` gets to see every request to the stations and the radar first.
    pub fn trouble(&self, answer: impl Fn(&str) -> Option<Result<HttpReply, Fault>> + Send + 'static) {
        *self.trouble.lock().unwrap() = Box::new(answer);
    }

    /// Requests to the stations and the radar since the last call.
    pub fn requests(&self) -> Vec<String> {
        let requests = std::mem::take(&mut self.world.state().requests);
        requests.into_iter().map(|r| r.url).filter(|url| !url.contains("uk-spot")).collect()
    }

    fn open_stations(&self) {
        let (files, clock, trouble) =
            (Arc::clone(&self.files), Arc::clone(&self.clock), Arc::clone(&self.trouble));
        self.world.on("https://met-office-land-observations-data.", move |request| {
            if let Some(answer) = trouble.lock().unwrap()(&request.url) {
                return answer;
            }
            let (files, now) = (files.lock().unwrap(), *clock.lock().unwrap());
            let there = files.iter().filter(|file| file.published <= now);
            let path = request.url.split_once(".com/").unwrap().1;
            let Some((_, query)) = path.split_once("?list-type=2&prefix=") else {
                return Ok(match there.into_iter().find(|file| file.key == path) {
                    Some(file) => reply(200, file.lines.join("\n")),
                    None => reply(404, ""),
                });
            };
            let mut xml = String::from("<ListBucketResult>");
            if let Some((_, after)) = query.split_once("&start-after=") {
                let folder = |file: &File| file.key.split_once('/').unwrap().0.to_owned();
                let mut folders: Vec<_> = there.map(folder).filter(|f| f.as_str() > after).collect();
                folders.sort();
                folders.dedup();
                for folder in folders {
                    write!(xml, "<CommonPrefixes><Prefix>{folder}/</Prefix></CommonPrefixes>").unwrap();
                }
            } else {
                let prefix = query.replace("%2F", "/");
                for file in there.filter(|file| file.key.starts_with(&prefix)) {
                    let at = file.published.rfc3339().replace('Z', ".000Z");
                    let key = &file.key;
                    write!(xml, "<Contents><Key>{key}</Key><LastModified>{at}</LastModified></Contents>")
                        .unwrap();
                }
            }
            Ok(reply(200, xml + "</ListBucketResult>"))
        });
    }

    fn open_radar(&self) {
        let (missing, clock, trouble) =
            (Arc::clone(&self.no_radar), Arc::clone(&self.clock), Arc::clone(&self.trouble));
        let recorded = fixture("http/013.bin");
        self.world.on("https://met-office-radar-obs-data.", move |request| {
            if let Some(answer) = trouble.lock().unwrap()(&request.url) {
                return answer;
            }
            let name = request.url.rsplit('/').next().unwrap();
            let time = UnixTime::parse(name.split_once('_').unwrap().0).unwrap();
            let is_out = time.plus(RADAR_DELAY) <= *clock.lock().unwrap();
            if !is_out || missing.lock().unwrap().contains(&time) {
                return Ok(reply(404, ""));
            }
            Ok(reply(200, frame_at(&recorded, time)))
        });
    }

    /// Adds the recorded files, moved to a number of days after 24 December.
    pub fn record(&self, days: i64) {
        self.files.lock().unwrap().extend(recorded().into_iter().map(|file| moved(&file, days)));
    }

    /// Changes the recorded file of one station that starts at this time, by its line of text.
    pub fn change(&self, station: &str, start: &str, change: impl FnOnce(&mut File)) {
        let mut files = self.files.lock().unwrap();
        let is_it = |file: &&mut File| {
            file.key.contains(&format!("/{station}_")) && file.key.contains(&format!("_{start}_"))
        };
        change(files.iter_mut().find(is_it).unwrap());
    }

    /// Every file for the hour from `start` comes out at `published` instead.
    pub fn delay(&self, start: &str, published: UnixTime) {
        let mut files = self.files.lock().unwrap();
        for file in files.iter_mut().filter(|file| file.key.contains(&format!("_{start}_"))) {
            file.published = published;
        }
    }

    /// Adds an hour of made-up readings, laid out like the recorded ones, that comes out as real ones do.
    pub fn add_hour(&self, station: &str, place: LatLon, start: UnixTime, celsius: f32) {
        let columns = recorded()[0].lines[0].clone();
        let good = r#"{"good": []}"#;
        let line = |minute: i64| {
            let (time, LatLon { lat, lon }) = (start.plus(minute * MINUTE).rfc3339(), place);
            format!("{time}|{station}|{lat}|{lon}|0.0|{good}|{celsius}|{good}{}", "||".repeat(5))
        };
        let last = start.plus(59 * MINUTE);
        let folder = format!("{}_{}_{}", last.plus(HOUR).compact(), start.compact(), last.compact());
        self.files.lock().unwrap().push(File {
            key: format!("{folder}/{station}_automatic_weather_station_x.csv"),
            published: start.plus(2 * HOUR),
            lines: std::iter::once(columns).chain((0..60).map(line)).collect(),
        });
    }
}

fn recorded() -> Vec<File> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/stations_20261224.psv.gz");
    let zipped = std::fs::read(path).unwrap();
    // A gzip header without a file name is 10 bytes long, and the checksum and length after the data are 8.
    let text = miniz_oxide::inflate::decompress_to_vec(&zipped[10..zipped.len() - 8]).unwrap();
    let mut files: Vec<File> = Vec::new();
    for line in String::from_utf8(text).unwrap().lines() {
        match line.strip_prefix("# ").and_then(|head| head.split_once(' ')) {
            Some((key, at)) => files.push(File {
                key: key.to_owned(),
                published: t(at.split_once('.').unwrap().0),
                lines: Vec::new(),
            }),
            None => files.last_mut().unwrap().lines.push(line.to_owned()),
        }
    }
    files
}

/// Changes the times and nothing else.
fn moved(file: &File, days: i64) -> File {
    let (folder, name) = file.key.split_once('/').unwrap();
    let later = |time: &str| t(time).plus(days * DAY);
    let folder: Vec<String> = folder.split('_').map(|time| later(time).compact()).collect();
    let line = |line: &String| match line.split_once('|') {
        Some((time, rest)) if time.ends_with('Z') => format!("{}|{rest}", later(time).rfc3339()),
        _ => line.clone(),
    };
    File {
        key: format!("{}/{name}", folder.join("_")),
        published: file.published.plus(days * DAY),
        lines: file.lines.iter().map(line).collect(),
    }
}

/// The recorded frame with the date and time in its headers changed.
fn frame_at(recorded: &[u8], time: UnixTime) -> Vec<u8> {
    let mut out = recorded.to_vec();
    let (date, clock) = (time.date().replace('-', ""), format!("{}00", time.compact().split_at(8).1));
    let changes = BTreeMap::from([("20261225", date), ("094500", clock)]);
    for (old, new) in changes {
        let places: Vec<_> =
            recorded.windows(old.len()).enumerate().filter(|(_, w)| *w == old.as_bytes()).collect();
        assert!(!places.is_empty());
        for (at, _) in places {
            out[at..at + new.len()].copy_from_slice(new.as_bytes());
        }
    }
    out
}
