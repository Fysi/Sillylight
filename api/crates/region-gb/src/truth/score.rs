//! Compares the forecast of the evening before with what fell.
//!
//! **What is compared.** The 12 hours from 08:00 local time, on every day and at every place. For a gauge it counts as
//! rain when at least 0.2 mm fell, which is one tip. The forecast's chance for 0.2 mm lies on a line between its published
//! ones for 0.1 and 0.25 mm. The radar misses such drizzle, so for the radar it takes 0.5 mm, which has a published chance.
//!
//! **One tip is not always rain.** On 18 to 24 December 2026, 56 of 1,618 gauge windows had a single tip where the radar
//! saw nothing. Of those, 41 came between 08:00 and 12:00, as dew or melting frost would. They count as rain here, because
//! leaving out only such windows would make the score look better than we can prove.
//!
//! **Who says what happened** is settled without looking at how much fell. A site belongs to its nearest gauge within
//! 5 km. If that gauge missed too many minutes, the day is undecided even when it caught rain: counting only the wet
//! ones among such days would make every forecast look too dry. The radar speaks for a site without a gauge, and after
//! 24 hours for one whose gauge missed too much.
//!
//! **What the radar may say.** About 0.5 mm in 12 hours, compared with 1,624 windows of those days in which a gauge worked:
//! * where it saw less than [`RADAR_DRY_MM`], the gauge had less than 0.5 mm in 670 of 701, 96%;
//! * where it saw at least [`RADAR_WET_MM`], the gauge had 0.5 mm or more in 611 of 665, 92%;
//! * in between, in 16% of the windows, it cannot tell.
//!
//! Asked about 0.2 mm, one in four of the days it calls dry would be wrong. Only gauges count towards the region's score: that is
//! about calls which the headline makes, and its event is 0.2 mm.

use super::{
    Job, NEAR_KM, NOTHING_YET, Notes, count, hours, hours_in, is_due,
    radar::{Seen, totals},
    receipts::{self, Day, Mark, Witness},
};
use crate::{clock, places, spot};
use sl_core::{
    Between, Bucket, Cell, DayTally, Error, LatLon, Ports, Probability, RainEvent, Result, UnixTime,
    distance_km,
    time::{DAY, HOUR},
};
use sl_metoffice::site::{Site, SiteTable};
use std::collections::BTreeMap;

const ROWS: &str = "gb.truth.day.";
/// How far back the receipts of one place go.
pub const DAYS: i64 = 14;
/// Local hour at which the window starts: the middle one of the five whose forecasts are kept.
const START: i64 = 8;
const PERIOD_H: u8 = 12;
const EVENT: RainEvent = RainEvent::over(PERIOD_H);
const RADAR_EVENT: RainEvent = RainEvent { min_mm_e2: 50, period_h: PERIOD_H };
/// How long after a window its last measurements are waited for.
pub const WAIT: i64 = DAY;
/// Scored when the last hour is in, and again after the stations have been read again.
const LOOKS: [i64; 3] = [2 * HOUR, 9 * HOUR, WAIT];
const RADAR_DRY_MM: f32 = 0.2;
const RADAR_WET_MM: f32 = 1.0;

/// One rain gauge over a whole window.
struct Gauge {
    name: String,
    place: LatLon,
    mm: f64,
    complete_hours: usize,
}

impl Gauge {
    fn worked(&self) -> bool {
        self.complete_hours == usize::from(PERIOD_H)
    }

    fn rained(&self) -> bool {
        // Sums of 0.2 are not exact.
        self.mm > EVENT.min_mm() - 0.001
    }
}

fn row(day: UnixTime) -> String {
    format!("{ROWS}{}", day.date())
}

/// Says when a day last failed. The day's own row may hold its score from an earlier look, which stays.
fn failed_row(day: UnixTime) -> String {
    format!("{ROWS}failed.{}", day.date())
}

pub fn window(day: UnixTime) -> Between {
    let from = clock::at(day, START);
    Between::new(from, from.plus(i64::from(PERIOD_H) * HOUR))
}

/// The local days that receipts are kept for, newest first.
pub fn days(now: UnixTime) -> impl Iterator<Item = UnixTime> {
    let today = clock::local_date(now);
    (0..=DAYS).map(move |back| today.plus(-back * DAY))
}

/// One day at a time, the newest first, once somebody has asked for the stations in every hour of the window.
pub fn due(notes: &Notes, now: UnixTime) -> Option<Job> {
    let is_ready = |day: &UnixTime| {
        let window = window(*day);
        let asked = |start| notes.get(&hours::row(start)).is_some();
        let failed = notes.get(&failed_row(*day)).is_some_and(|last| now.since(last.updated_at) < HOUR);
        !failed && is_due(window.to, &LOOKS, notes.get(&row(*day)), now) && hours_in(window).all(asked)
    };
    days(now).find(is_ready).map(|day| Job::Score { date: day.date() })
}

/// Scores a day. For an hour after it failed the planner names other days, or no older one would get its turn.
pub async fn score(ports: &Ports, day: UnixTime, now: UnixTime) -> Result<()> {
    let result = compare(ports, day, now).await;
    if result.is_err() {
        ports.db.set_state(&failed_row(day), "", now).await?;
    }
    result
}

async fn compare(ports: &Ports, day: UnixTime, now: UnixTime) -> Result<()> {
    let (date, window) = (day.date(), window(day));
    if !is_due(window.to, &LOOKS, ports.db.state(&row(day)).await?.as_ref(), now) {
        return Ok(());
    }
    let Some(forecast) = Forecast::read(ports, &date, window).await? else {
        // A new installation needs a few hours to archive them all.
        return ports.db.set_state(&row(day), NOTHING_YET, now).await;
    };
    let gauges = gauges(ports, window).await?;
    let radar = totals(ports, &date, window, &forecast.sites).await?;
    let is_final = now >= window.to.plus(WAIT);
    let mark = |(site, said): &(Site, Said)| {
        let id = site.id.to_string();
        let mark = judge(*said, nearest_gauge(&gauges, site.place), radar.at(&id), is_final);
        (id, mark)
    };
    let sites: BTreeMap<String, Mark> = forecast.said.iter().map(mark).collect();
    let tally = forecast.tally(date.clone(), &gauges);
    let known = sites.values().filter(|mark| mark.happened.is_some()).count();
    ports.telemetry.event(
        "gb.truth.score",
        &[
            ("gauges", tally.buckets.iter().map(|bucket| i64::from(bucket.said)).sum()),
            ("gauges_undecided", tally.undecided.into()),
            ("sites", count(sites.len())),
            ("sites_known", count(known)),
        ],
    );
    let Forecast { issued_at, replayed, .. } = forecast;
    receipts::add(
        ports,
        date,
        Day { window, issued_at, event: EVENT, radar_event: RADAR_EVENT, replayed, sites },
        now,
    )
    .await?;
    // While an hour is not out, the gauges are waited for and the region has no score.
    let value = if Notes::read(ports).await?.have_hours(hours_in(window)) {
        serde_json::to_string(&tally).map_err(|_| Error::Internal("day row"))?
    } else {
        NOTHING_YET.to_owned()
    };
    ports.db.set_state(&row(day), &value, now).await
}

/// What was said on the evening before about one window.
struct Forecast {
    sites: SiteTable,
    issued_at: UnixTime,
    /// The forecast was put together after the window had begun.
    replayed: bool,
    said: Vec<(Site, Said)>,
}

/// The chances of what each witness counts as rain.
#[derive(Clone, Copy)]
struct Said {
    to_a_gauge: Probability,
    to_the_radar: Probability,
}

impl Forecast {
    /// `None` when that evening is not archived, or this window was not among its forecasts.
    async fn read(ports: &Ports, date: &str, window: Between) -> Result<Option<Self>> {
        let archived = spot::archived(ports, date).await?;
        let Some((archived, sites)) = archived.zip(spot::sites(ports).await?) else { return Ok(None) };
        let about = |site: &Site| {
            let windows = archived.windows(site.id);
            let (issued_at, odds) = windows.into_iter().find(|(_, odds)| odds.window == window)?;
            let chance = |event| odds.odds.chance_of(event);
            let said = Said { to_a_gauge: chance(EVENT)?, to_the_radar: chance(RADAR_EVENT)? };
            Some((*site, issued_at, said))
        };
        let found: Vec<_> = sites.sites().iter().filter_map(about).collect();
        // One file holds a window for all sites, so they were all issued at once.
        let Some((_, issued_at, _)) = found.first().copied() else { return Ok(None) };
        let said = found.into_iter().map(|(site, _, said)| (site, said)).collect();
        Ok(Some(Self { sites, issued_at, replayed: archived.made_at() > window.from, said }))
    }

    /// Every gauge against the forecast site nearest to it. A site with two gauges counts twice, and one without does
    /// not count.
    fn tally(&self, date: String, gauges: &[Gauge]) -> DayTally {
        let mut undecided = 0;
        let mut buckets = [Bucket::default(); 10];
        let mut squared_error = 0.0;
        for gauge in gauges {
            let by_distance =
                |(site, said): &(Site, Said)| (distance_km(site.place, gauge.place), said.to_a_gauge);
            let nearest = self.said.iter().map(by_distance).min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, said)) = nearest.filter(|(km, _)| *km <= NEAR_KM) else { continue };
            if !gauge.worked() {
                undecided += 1;
                continue;
            }
            let (said, happened) = (said.get(), gauge.rained());
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0 to 10 fits")]
            if let Some(bucket) = buckets.get_mut(((said * 10.0) as usize).min(9)) {
                bucket.said += 1;
                bucket.happened += u32::from(happened);
                bucket.sum += said;
            }
            squared_error += (said - f64::from(u8::from(happened))).powi(2);
        }
        DayTally { date, replayed: self.replayed, event: EVENT, buckets, squared_error, undecided }
    }
}

/// Every British station that had a working rain gauge at some time in the window or in the day before it. One that
/// has been silent since then is late, and has to be waited for.
async fn gauges(ports: &Ports, window: Between) -> Result<Vec<Gauge>> {
    let mut gauges: BTreeMap<String, Gauge> = BTreeMap::new();
    for start in hours_in(Between::new(window.from.plus(-DAY), window.to)) {
        let stations = hours::stored(ports, start).await?;
        for (id, station) in stations.into_iter().filter(|(_, station)| station.has_gauge()) {
            let gauge = gauges.entry(id).or_insert(Gauge {
                name: String::new(),
                place: station.place,
                mm: 0.0,
                complete_hours: 0,
            });
            if window.contains(start) {
                gauge.mm += station.rain_mm;
                gauge.complete_hours += usize::from(station.rain_is_complete());
            }
            gauge.name = station.name;
        }
    }
    Ok(gauges.into_values().filter(|gauge| places::is_british(Cell::containing(gauge.place))).collect())
}

fn nearest_gauge(gauges: &[Gauge], place: LatLon) -> Option<&Gauge> {
    let all = gauges.iter().map(|gauge| (gauge, distance_km(gauge.place, place)));
    all.min_by(|a, b| a.1.total_cmp(&b.1)).filter(|(_, km)| *km <= NEAR_KM).map(|(gauge, _)| gauge)
}

/// Settles who says what happened first, and only then looks at how much fell.
fn judge(said: Said, gauge: Option<&Gauge>, radar: Option<Seen>, is_final: bool) -> Mark {
    let unknown = Mark { said: said.to_a_gauge, happened: None, witness: None, waiting: false };
    match (gauge, radar) {
        (Some(gauge), _) if gauge.worked() => {
            let witness = Witness::Gauge { name: gauge.name.clone(), place: gauge.place };
            Mark { happened: Some(gauge.rained()), witness: Some(witness), ..unknown }
        }
        (Some(_), _) if !is_final => Mark { waiting: true, ..unknown },
        (_, Some(Seen { mm, is_all })) => {
            let happened = match mm {
                RADAR_WET_MM.. => Some(true),
                ..RADAR_DRY_MM if is_all => Some(false),
                _ => None,
            };
            Mark { said: said.to_the_radar, happened, witness: Some(Witness::Radar), waiting: false }
        }
        _ => unknown,
    }
}

/// The region's scores of the last `days` days. One without any gauges has nothing in its buckets.
pub async fn tallies(ports: &Ports, now: UnixTime, days: i64) -> Result<Vec<DayTally>> {
    let first = row(clock::local_date(now).plus(-days * DAY));
    let rows = ports.db.states(ROWS).await?;
    let recent = rows.iter().filter(|state| state.key >= first);
    Ok(recent.filter_map(|state| serde_json::from_str(&state.value).ok()).collect())
}

pub async fn tidy(ports: &Ports, now: UnixTime, days: i64) -> Result<()> {
    // A day is scored at most two weeks after it was over.
    ports.db.forget_states(ROWS, now.plus(-(days + 1) * DAY)).await.map(|_| ())
}
