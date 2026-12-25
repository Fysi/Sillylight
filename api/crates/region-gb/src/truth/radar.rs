//! The rain radar: the newest frame for requests, and daily totals for the receipts.

use super::{Job, Notes, delete_before, load, radar_source, save, upstream};
use futures_util::{StreamExt, stream};
use sl_core::{
    Between, Cell, Error, LatLon, NearbyRain, Ports, RadarLook, Result, UnixTime,
    time::{DAY, MINUTE},
};
use sl_metoffice::{
    bucket,
    radar::{BUCKET, Frame, Pixel, STEP, key},
    site::SiteTable,
};
use std::collections::BTreeMap;

pub const PROVIDER: &str = "met-office-radar";
/// Holds the time of the frame that is stored.
pub const ROW: &str = "gb.truth.radar";
const NEWEST: &str = "gb/truth/radar/newest";
const TOTALS: &str = "gb/truth/radar-days/";
const KEEP_DAYS: i64 = 16;
/// Files are 0.2 to 0.5 MB.
const MAX_BYTES: usize = 4 << 20;

/// Frames come out 5.4 to 9.2 minutes after the moment they show, and 95% of them within 6.2 minutes. Measured on 1,405
/// frames, 11 to 25 December 2026.
const FIRST_LOOK: i64 = 5 * MINUTE;
/// Until this age a missing frame is asked for again in half a minute. After that the planner asks.
const EXPECTED_BY: i64 = 8 * MINUTE;
const TOO_OLD: i64 = 45 * MINUTE;
/// How far the engine looks for the rain behind a rainbow. At most 317 pixels, so none has to be left out.
const NEARBY_KM: f64 = 10.0;
/// The same distance in whole pixels, whichever corner of its own pixel the place is in.
const NEARBY_PIXELS: usize = 11;

/// The newest quarter hour that can have been published.
fn newest(now: UnixTime) -> UnixTime {
    UnixTime(now.plus(-FIRST_LOOK).0.div_euclid(STEP) * STEP)
}

pub fn due(notes: &Notes, now: UnixTime) -> Option<Job> {
    let wanted = newest(now).stamp();
    let have = notes.get(ROW).is_some_and(|state| state.value == wanted);
    (!have).then_some(Job::Frame)
}

pub async fn fetch(ports: &Ports, now: UnixTime) -> Result<()> {
    let time = newest(now);
    if ports.db.state(ROW).await?.is_some_and(|state| state.value == time.stamp()) {
        return Ok(());
    }
    let Some(bytes) = download(ports, time).await? else {
        let is_late = now.since(time) >= EXPECTED_BY;
        return if is_late { Ok(()) } else { Err(Error::Busy { retry_after_secs: 30 }) };
    };
    // A file that cannot be read must not replace one that can.
    open(&bytes, time).map_err(unreadable)?;
    ports.blobs.put(NEWEST, bytes).await?;
    ports.db.set_state(ROW, &time.stamp(), now).await
}

async fn download(ports: &Ports, time: UnixTime) -> Result<Option<bytes::Bytes>> {
    bucket::get(&*ports.http, BUCKET, &key(time), MAX_BYTES).await.map_err(|fault| upstream(PROVIDER, fault))
}

fn unreadable(error: sl_metoffice::Error) -> Error {
    upstream(PROVIDER, error)
}

/// The frame of this quarter hour, and not an older one under its name.
fn open(bytes: &[u8], time: UnixTime) -> Result<Frame<'_>, sl_metoffice::Error> {
    let frame = Frame::open(bytes)?;
    if frame.time != time {
        return Err(sl_metoffice::Error::Corrupt { what: "radar frame (another time)" });
    }
    Ok(frame)
}

/// Rain at a place and around it, from the stored frame. `None` when that is missing or too old.
pub async fn look(ports: &Ports, cell: Cell, now: UnixTime) -> Result<Option<RadarLook>> {
    let Some(bytes) = ports.blobs.get(NEWEST).await? else { return Ok(None) };
    let frame = Frame::open(&bytes).map_err(unreadable)?;
    if now.since(frame.time) > TOO_OLD {
        return Ok(None);
    }
    let place = cell.centre();
    let pixels = frame.around(place, NEARBY_PIXELS).map_err(unreadable)?;
    let here = pixels.iter().find(|pixel| pixel.east_km.abs() <= 0.5 && pixel.north_km.abs() <= 0.5);
    let mut nearby: Vec<NearbyRain> = pixels.iter().filter_map(|pixel| rain(place, pixel)).collect();
    nearby.sort_by(|a, b| a.distance_km.total_cmp(&b.distance_km));
    Ok(Some(RadarLook {
        at: frame.time,
        here_mm_h: here.and_then(|pixel| pixel.rate),
        nearby,
        sources: vec![radar_source()],
    }))
}

/// Any rain at all in this pixel, if it is near enough.
#[allow(clippy::cast_possible_truncation, reason = "distances and angles")]
fn rain(place: LatLon, pixel: &Pixel) -> Option<NearbyRain> {
    let mm_h = pixel.rate.filter(|rate| *rate > 0.0)?;
    let distance_km = pixel.east_km.hypot(pixel.north_km);
    let on_the_grid = pixel.east_km.atan2(pixel.north_km).to_degrees();
    let bearing_deg = (on_the_grid + grid_north(place)).rem_euclid(360.0) as f32;
    (distance_km <= NEARBY_KM).then_some(NearbyRain { distance_km: distance_km as f32, bearing_deg, mm_h })
}

/// Degrees clockwise from true north to the north of the National Grid, which is true only at 2° W. It is 3° out in
/// East Anglia.
fn grid_north(place: LatLon) -> f64 {
    (place.lon + 2.0) * place.lat.to_radians().sin()
}

/// What the radar saw fall at each site in the window of a day.
pub struct Totals {
    /// By site ID. A site that is out of sight in any frame is left out.
    mm: BTreeMap<String, f32>,
    /// False while frames are missing. The totals can be too low then.
    is_all: bool,
}

/// What it saw at one site.
pub struct Seen {
    pub mm: f32,
    pub is_all: bool,
}

impl Totals {
    pub fn at(&self, site: &str) -> Option<Seen> {
        self.mm.get(site).map(|mm| Seen { mm: *mm, is_all: self.is_all })
    }
}

pub async fn totals(ports: &Ports, date: &str, window: Between, sites: &SiteTable) -> Result<Totals> {
    let key = format!("{TOTALS}{date}");
    if let Some(mm) = load(ports, &key).await? {
        return Ok(Totals { mm, is_all: true });
    }
    let places: Vec<LatLon> = sites.sites().iter().map(|site| site.place).collect();
    let (totals, frames) = add_up(ports, window, &places).await?;
    let ids = sites.sites().iter().map(|site| site.id.to_string());
    let mm = ids.zip(totals).filter_map(|(id, mm)| Some((id, mm?))).collect();
    let is_all = frames == window.seconds() / STEP;
    // Otherwise the next look at this day adds it up again, with the frames that came out since.
    if is_all {
        save(ports, &key, &mm).await?;
    }
    Ok(Totals { mm, is_all })
}

/// The totals, and how many frames could be read. Each counts for the quarter hour that starts with it.
async fn add_up(ports: &Ports, window: Between, places: &[LatLon]) -> Result<(Vec<Option<f32>>, i64)> {
    const HOURS: f32 = 0.25;
    let times = (0..window.seconds() / STEP).map(|n| window.from.plus(n * STEP));
    let mut frames = stream::iter(times)
        .map(|time| async move { (time, download(ports, time).await) })
        .buffer_unordered(4);
    let (mut totals, mut count) = (None, 0);
    while let Some((time, bytes)) = frames.next().await {
        let Some(bytes) = bytes? else { continue };
        match open(&bytes, time).and_then(|frame| frame.at(places)) {
            Ok(rates) => {
                count += 1;
                let totals = totals.get_or_insert_with(|| vec![Some(0.0); places.len()]);
                for (total, rate) in totals.iter_mut().zip(rates) {
                    *total = total.zip(rate).map(|(total, rate)| total + rate * HOURS);
                }
            }
            Err(error) => ports.telemetry.fault("gb.truth.radar", &unreadable(error)),
        }
    }
    Ok((totals.unwrap_or_else(|| vec![None; places.len()]), count))
}

pub async fn tidy(ports: &Ports, now: UnixTime) -> Result<()> {
    if ports.db.state(ROW).await?.is_some_and(|state| now.since(state.updated_at) > DAY) {
        ports.blobs.delete(&[NEWEST.to_owned()]).await?;
    }
    delete_before(ports, TOTALS, &now.plus(-KEEP_DAYS * DAY).date()).await
}
