//! Our own copy of England's laser scan.
//!
//! The Environment Agency has no range requests: a 5 km square is two zips of about 65 MB, one for the surface and
//! one for the ground. A square that somebody asks for is copied into our bucket once, by a job, and read from
//! there. Each file has a row that says how that went. No row, or a row that is not readable, means it is not
//! here: that is never taken for open sky.

use super::{
    files::{Files, unreadable},
    osgrid,
    stop::Stop,
    survey::{Model, Place, Tile},
};
use bytes::Bytes;
use futures_util::future::try_join_all;
use serde::{Deserialize, Serialize};
use sl_core::{
    Error, Fault, Job, Ports, Result, UnixTime,
    ports::{ByteStream, Caps, HttpRequest, Spend, Upload},
};
use sl_patch::{PatchError, zip_stream::ZipStream};

/// For rows, leases and stored files alike.
const PREFIX: &str = "gb/lidar/england-2022/";
const AGENCY: &str = "Environment Agency";

/// How many bytes of scans we keep. The squares nobody has asked about for longest go first.
const MOST_STORED_BYTES: u64 = 40_000_000_000;
/// Files fetched in a day, for everybody together: 6.5 GB.
const FILES_A_DAY: f64 = 100.0;
/// The Agency's fair-use page allows a crawler ten requests a minute.
const PACE: Caps = Caps { minute: 5.0, hour: 60.0, day: 2.0 * FILES_A_DAY };
const PACE_ACCOUNT: &str = "gb.lidar.agency";
const NEW_FILES_ACCOUNT: &str = "gb.lidar.new-files";

/// One download at a time, whoever asks.
const DOWNLOAD_LEASE: &str = "gb/lidar/download";
/// Longer than the slowest download and its deadline.
const DOWNLOAD_LEASE_SECS: u32 = 600;
/// The slowest that finished took 107 seconds.
const DOWNLOAD_TIMEOUT_MS: u32 = 300_000;
const LARGEST_ZIP: usize = 128 * 1024 * 1024;
const PART: usize = 8 * 1024 * 1024;

/// A file that was asked for and has not come by then is asked for again.
const ASKED_LEASE_SECS: u32 = 1800;
/// Median download and storing.
const SECS_PER_FILE: u32 = 30;
/// "No such square" is believed for this long.
const EMPTY_FOR_SECS: i64 = 30 * 86_400;
/// How often a used square's row is written, which is what keeps it.
const USED_EVERY_SECS: i64 = 86_400;
const FIRST_RETRY_SECS: i64 = 60;
const LAST_RETRY_SECS: i64 = 6 * 3600;

/// One of the two files for a 5 km square. Rows and columns count squares from the grid origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnglishFile {
    pub col: u32,
    pub row: u32,
    pub model: Model,
}

/// What a file's row says. No row means that nobody has asked for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Copy {
    Stored {
        bytes: u64,
    },
    /// The Agency says there is no such square.
    Empty,
    Failed {
        tries: u32,
        again_at: UnixTime,
    },
}

impl EnglishFile {
    fn name(self) -> String {
        osgrid::environment_agency_name(self.col, self.row).unwrap_or_default()
    }

    /// Names the 5 km square, never anything smaller.
    fn key(self) -> String {
        let model = if self.model == Model::Surface { "surface" } else { "ground" };
        format!("{PREFIX}{}/{model}", self.name())
    }

    pub fn blob_key(self) -> String {
        format!("{}.tif", self.key())
    }

    fn url(self) -> String {
        let product = match self.model {
            Model::Surface => "lidar_composite_first_return_dsm",
            Model::Ground => "lidar_composite_dtm",
        };
        format!("https://environment.data.gov.uk/tiles/collections/survey/{product}/2022/1/{}", self.name())
    }
}

/// Marks what is confirmed empty, asks for what is missing, and says whether the rest is here. `needed` has every
/// English file that the place needs.
pub async fn ready(ports: &Ports, needed: &[EnglishFile], tiles: &mut [Tile]) -> Result<(), Stop> {
    let now = ports.clock.now();
    let (mut waiting, mut held_up) = (0, None);
    let rows = try_join_all(needed.iter().map(|file| known(ports, *file))).await?;
    for (file, row) in needed.iter().zip(rows) {
        match row {
            Some((Copy::Stored { bytes }, used_at)) => {
                if now.since(used_at) >= USED_EVERY_SECS {
                    record(ports, *file, &Copy::Stored { bytes }, now).await?;
                }
            }
            Some((Copy::Empty, at)) if now.since(at) < EMPTY_FOR_SECS => leave_out(tiles, *file),
            Some((Copy::Failed { again_at, .. }, _)) if again_at > now => {
                held_up = held_up.max(Some(wait(now, again_at)));
            }
            _ => {
                ask(ports, *file, now).await?;
                waiting += 1;
            }
        }
    }
    match held_up {
        Some(retry_after_secs) => Err(Stop::Busy { retry_after_secs }),
        None if waiting > 0 => Err(Stop::Preparing { retry_after_secs: waiting * SECS_PER_FILE }),
        None => Ok(()),
    }
}

fn leave_out(tiles: &mut [Tile], empty: EnglishFile) {
    for tile in tiles.iter_mut().filter(|t| t.place(empty.model) == Some(Place::Copied(empty))) {
        match empty.model {
            Model::Surface => tile.has_surface = false,
            Model::Ground => tile.has_ground = false,
        }
    }
}

fn wait(now: UnixTime, until: UnixTime) -> u32 {
    u32::try_from(until.since(now)).unwrap_or(0).max(1)
}

async fn known(ports: &Ports, file: EnglishFile) -> Result<Option<(Copy, UnixTime)>> {
    let row = ports.db.state(&file.key()).await?;
    Ok(row.and_then(|row| Some((serde_json::from_str(&row.value).ok()?, row.updated_at))))
}

async fn record(ports: &Ports, file: EnglishFile, copy: &Copy, now: UnixTime) -> Result<()> {
    let value = serde_json::to_string(copy).map_err(|_| Error::Internal("scan row"))?;
    ports.db.set_state(&file.key(), &value, now).await
}

async fn forget(ports: &Ports, file: EnglishFile, now: UnixTime) -> Result<()> {
    ports.db.forget_states(&file.key(), now.plus(1)).await.map(|_| ())
}

/// Queues one copy, however many people ask at once.
async fn ask(ports: &Ports, file: EnglishFile, now: UnixTime) -> Result<()> {
    if !ports.db.lease(&file.key(), ASKED_LEASE_SECS, now).await? {
        return Ok(());
    }
    let asked = spend_and_queue(ports, file, now).await;
    if asked.is_err() {
        ports.db.release(&file.key()).await?;
    }
    asked
}

async fn spend_and_queue(ports: &Ports, file: EnglishFile, now: UnixTime) -> Result<()> {
    let spent = ports.db.spend(NEW_FILES_ACCOUNT, 1.0, Caps::daily(FILES_A_DAY), now).await?;
    if let Spend::Refused { retry_at } = spent {
        return Err(Error::OverBudget {
            what: "new squares of the laser scan",
            retry_after_secs: wait(now, retry_at),
        });
    }
    let job = crate::jobs::to_value(&crate::jobs::Job::Lidar(super::Job::Copy(file)))?;
    ports.queue.send(&[Job::Region { region: "gb".into(), job }]).await
}

/// Drops the rows of files that are not in the bucket after all, so that the next look asks for them again.
pub async fn forget_lost(ports: &Ports, needed: &[EnglishFile]) -> Result<()> {
    let now = ports.clock.now();
    for file in needed {
        if ports.blobs.get_range(&file.blob_key(), 0..1).await?.is_none() {
            forget(ports, *file, now).await?;
        }
    }
    Ok(())
}

/// Copies one file. A failure is written down with a time to try again, and somebody asking after that queues it
/// again. So a square that nobody wants any more is not fetched for ever.
pub async fn copy(ports: &Ports, file: EnglishFile, now: UnixTime) -> Result<()> {
    let before = known(ports, file).await?.map(|(copy, _)| copy);
    if matches!(before, Some(Copy::Stored { .. })) {
        return Ok(());
    }
    if !ports.db.lease(DOWNLOAD_LEASE, DOWNLOAD_LEASE_SECS, now).await? {
        return Err(Error::Busy { retry_after_secs: SECS_PER_FILE });
    }
    // Only now, because waiting for a turn is not a download.
    let fetched = match ports.db.spend(PACE_ACCOUNT, 1.0, PACE, now).await {
        Ok(Spend::Granted) => Ok(fetch(ports, file).await),
        Ok(Spend::Refused { retry_at }) => Err(Error::RateLimited { retry_after_secs: wait(now, retry_at) }),
        Err(error) => Err(error),
    };
    ports.db.release(DOWNLOAD_LEASE).await?;
    let fetched = fetched?;
    // Downloading took a while.
    let now = ports.clock.now();
    let copy = match fetched {
        Ok(copy) => copy,
        Err(error) => {
            ports.telemetry.fault("gb.lidar.copy", &error);
            if matches!(error, Error::Upstream { fault: Fault::Limited { .. }, .. }) {
                ports.db.hold(PACE_ACCOUNT, now.plus(15 * 60)).await?;
            }
            failed(before, now)
        }
    };
    if let Copy::Stored { bytes } = copy {
        ports.telemetry.event("gb.lidar.copy", &[("bytes", i64::try_from(bytes).unwrap_or(i64::MAX))]);
    }
    record(ports, file, &copy, now).await?;
    ports.db.release(&file.key()).await
}

/// One minute, then four times as long each time.
fn failed(before: Option<Copy>, now: UnixTime) -> Copy {
    let tried = if let Some(Copy::Failed { tries, .. }) = before { tries } else { 0 };
    let secs = FIRST_RETRY_SECS.saturating_mul(4_i64.saturating_pow(tried)).min(LAST_RETRY_SECS);
    Copy::Failed { tries: tried.saturating_add(1), again_at: now.plus(secs) }
}

async fn fetch(ports: &Ports, file: EnglishFile) -> Result<Copy> {
    let agency = |fault| Error::upstream(AGENCY, fault);
    let request = HttpRequest::get(file.url()).limits(DOWNLOAD_TIMEOUT_MS, LARGEST_ZIP);
    let (status, mut body) = ports.http.stream(request).await.map_err(agency)?;
    match status {
        200 => {}
        404 if says_not_found(body.as_mut()).await => return Ok(Copy::Empty),
        429 => return Err(agency(Fault::Limited { retry_after_secs: None })),
        status => return Err(agency(Fault::Status(status))),
    }
    let mut upload = ports.blobs.upload(&file.blob_key()).await?;
    let bytes = match unpack(body.as_mut(), upload.as_mut()).await {
        Ok(bytes) => bytes,
        Err(error) => {
            upload.abort().await?;
            return Err(error);
        }
    };
    upload.finish().await?;
    match inspect(ports, file).await {
        Ok(()) => Ok(Copy::Stored { bytes }),
        Err(error) => {
            ports.blobs.delete(&[file.blob_key()]).await?;
            Err(error)
        }
    }
}

/// The Agency also answers 404 with a web page for squares that it has. Only its own "not_found" counts:
/// `{"message":"No data available for tile 'TV9000'","statusCode":404,"code":"not_found"}`.
async fn says_not_found(body: &mut dyn ByteStream) -> bool {
    #[derive(Deserialize)]
    struct Answer {
        code: String,
    }
    let mut text = Vec::new();
    while let Ok(Some(more)) = body.next().await {
        text.extend_from_slice(&more);
        if text.len() > 4096 {
            return false;
        }
    }
    serde_json::from_slice::<Answer>(&text).is_ok_and(|answer| answer.code == "not_found")
}

/// Streams the GeoTIFF out of the zip into our bucket and returns its size. Holds one part at a time.
async fn unpack(body: &mut dyn ByteStream, upload: &mut dyn Upload) -> Result<u64> {
    let agency = |fault| Error::upstream(AGENCY, fault);
    let mut zip = ZipStream::default();
    let mut waiting = Vec::with_capacity(PART + PART / 8);
    while !zip.is_done() {
        let more = body.next().await.map_err(agency)?;
        let more = more.ok_or(agency(Fault::Incomplete("download")))?;
        zip.push(&more, |bytes| waiting.extend_from_slice(bytes)).map_err(|e| e.from_provider(AGENCY))?;
        while waiting.len() >= PART {
            let mut next = Vec::with_capacity(PART + PART / 8);
            next.extend_from_slice(waiting.get(PART..).unwrap_or(&[]));
            waiting.truncate(PART);
            upload.part(Bytes::from(std::mem::replace(&mut waiting, next))).await?;
        }
    }
    if !waiting.is_empty() {
        upload.part(Bytes::from(waiting)).await?;
    }
    Ok(zip.written())
}

/// Whether the file opens and is the square we asked for. Anything else would read as open sky later.
async fn inspect(ports: &Ports, file: EnglishFile) -> Result<()> {
    let files = Files::new(ports);
    let tiff = files.open(Place::Copied(file)).await?;
    let level = tiff.levels.first().ok_or_else(|| unreadable(PatchError::Truncated))?;
    let is = level.bbox();
    let (west, south) = (f64::from(file.col) * 5000.0, f64::from(file.row) * 5000.0);
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    let ours = near(is.west, west) && near(is.south, south) && near(is.east, west + 5000.0);
    let right = ours && near(is.north, south + 5000.0) && near(level.sx, 1.0);
    right.then_some(()).ok_or(Error::upstream(AGENCY, Fault::Unreadable("not the square asked for")))
}

/// Keeps the bucket under its size, and removes files that no row knows about.
pub async fn tidy(ports: &Ports, now: UnixTime) -> Result<()> {
    // A file that is being copied has no row yet.
    if !ports.db.lease(DOWNLOAD_LEASE, DOWNLOAD_LEASE_SECS, now).await? {
        return Err(Error::Busy { retry_after_secs: SECS_PER_FILE });
    }
    let tidied = make_room(ports, MOST_STORED_BYTES, now).await;
    ports.db.release(DOWNLOAD_LEASE).await?;
    let (kept, removed) = tidied?;
    ports.telemetry.event("gb.lidar.tidy", &[("kept", kept), ("removed", removed)]);
    Ok(())
}

async fn make_room(ports: &Ports, most_bytes: u64, now: UnixTime) -> Result<(i64, i64)> {
    let mut stored: Vec<(UnixTime, String, u64)> = Vec::new();
    for row in ports.db.states(PREFIX).await? {
        if let Ok(Copy::Stored { bytes }) = serde_json::from_str(&row.value) {
            stored.push((row.updated_at, row.key, bytes));
        }
    }
    stored.sort_by_key(|(used_at, _, _)| std::cmp::Reverse(*used_at));
    let mut total = 0u64;
    let (mut kept, mut gone) = (Vec::new(), Vec::new());
    for (_, key, bytes) in stored {
        total = total.saturating_add(bytes);
        let file = format!("{key}.tif");
        if total <= most_bytes {
            kept.push(file);
        } else {
            // The row goes first. A row without its file would promise a scan that is not there.
            ports.db.forget_states(&key, now.plus(1)).await?;
            gone.push(file);
        }
    }
    // A listing stops at 1,000 names, so it may not have the ones that go.
    let listed = ports.blobs.list(PREFIX).await?;
    let strays = listed.into_iter().filter(|file| !kept.contains(file) && !gone.contains(file));
    let strays: Vec<String> = strays.collect();
    gone.extend(strays);
    ports.blobs.delete(&gone).await?;
    let count = |list: &[String]| i64::try_from(list.len()).unwrap_or(i64::MAX);
    Ok((count(&kept), count(&gone)))
}
