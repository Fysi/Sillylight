//! Answers a request from the stored objects.

use super::{nearest, store, store::Stored, upstream};
use futures_util::future::join_all;
use sl_core::{
    Between, Cell, Error, Fault, Hour, Input, LicenceClass, NearForecast, Ports, Probability, RainOdds,
    Result, Site, Source, Spread, UnixTime, WindowOdds, time::HOUR,
};
use sl_metoffice::{
    param::{self, SPECS, Spec},
    series::Step,
    site::{SiteId, SiteTable},
};
use std::collections::BTreeMap;

/// Values blended longer ago than this are not shown. The slowest files are renewed every six to eight hours.
const TOO_OLD: i64 = 12 * HOUR;
const KELVIN: f32 = 273.15;

/// The forecast at the site that stands for `cell`. An error when nothing is stored, or when it says nothing recent
/// about the current hour.
pub async fn forecast(ports: &Ports, cell: Cell, now: UnixTime) -> Result<NearForecast> {
    let stored = store::all(ports).await?;
    let main =
        stored.get(param::TEMPERATURE.param).ok_or(upstream(Fault::Incomplete("nothing loaded yet")))?;
    let sites = store::sites(ports, &main.header.site_table).await?;
    let (_, site, km) = nearest::choose(&sites, cell.centre()).ok_or(Error::Storage("spot sites"))?;

    let known = (main.header.site_table.as_str(), &sites);
    let reads = stored.values().map(|s| read(ports, s, known, site.id));
    let found = stored.keys().map(String::as_str).zip(join_all(reads).await).collect();
    let rows = Rows::new(found, now);

    let hours = rows.hours(now.hour_floor());
    let current = hours.first().filter(|h| h.temp_c.is_some() && h.rain.is_some());
    let (Some(_), Some((oldest_at, issued_at))) = (current, rows.ages()) else {
        return Err(upstream(Fault::Incomplete("the stored forecast is too old")));
    };
    Ok(NearForecast {
        site: Site {
            id: site.id.to_string(),
            name: None,
            #[allow(clippy::cast_possible_truncation, reason = "a distance")]
            distance_km: km as f32,
            altitude_m: site.altitude,
        },
        issued_at,
        oldest_at,
        calibrated: true,
        missing: missing(&hours),
        windows: rows.windows(),
        hours,
        sources: vec![source()],
    })
}

/// One site's row of one parameter. A row that cannot be read is missing, and the rest still counts.
async fn read(ports: &Ports, stored: &Stored, known: (&str, &SiteTable), site: SiteId) -> Vec<Step> {
    match try_read(ports, stored, known, site).await {
        Ok(steps) => steps,
        Err(error) => {
            ports.telemetry.fault("gb.spot.read", &error);
            Vec::new()
        }
    }
}

async fn try_read(
    ports: &Ports,
    stored: &Stored,
    (name, sites): (&str, &SiteTable),
    site: SiteId,
) -> Result<Vec<Step>> {
    // While a new list of sites is coming in, parameters can differ in which one they use.
    let row = if stored.header.site_table == name {
        sites.row(site)
    } else {
        store::sites(ports, &stored.header.site_table).await?.row(site)
    };
    let range = row.and_then(|r| stored.header.row_range(r)).ok_or(Error::Storage("spot row"))?;
    let bytes = ports.blobs.get_range(&stored.key, range.start as u64..range.end as u64).await?;
    stored.header.read_row(&bytes.ok_or(Error::Storage("spot object"))?, site).map_err(upstream)
}

/// Everything stored for one site, by parameter and valid time.
struct Rows<'a>(BTreeMap<&'a str, BTreeMap<UnixTime, Step>>);

impl<'a> Rows<'a> {
    /// Leaves out what is over and what was blended too long ago.
    fn new(found: BTreeMap<&'a str, Vec<Step>>, now: UnixTime) -> Self {
        let current = now.hour_floor();
        let keep =
            |spec: &Spec, step: &Step| start(spec, step.valid) >= current && now.since(step.blend) <= TOO_OLD;
        let rows = found.into_iter().filter_map(|(name, steps)| {
            let spec = param::spec(name)?;
            Some((name, steps.into_iter().filter(|s| keep(spec, s)).map(|s| (s.valid, s)).collect()))
        });
        Self(rows.collect())
    }

    /// Oldest and newest blend time in use.
    fn ages(&self) -> Option<(UnixTime, UnixTime)> {
        let blends = || self.0.values().flat_map(BTreeMap::values).map(|s| s.blend);
        blends().min().zip(blends().max())
    }

    /// The value for the hour that starts at `at`, or for that moment.
    fn values(&self, spec: &Spec, at: UnixTime) -> Option<&[Option<f32>]> {
        let valid = at.plus(i64::from(spec.period_h) * HOUR);
        self.0.get(spec.param)?.get(&valid).map(|s| s.values.as_slice())
    }

    fn spread(&self, spec: &Spec, at: UnixTime, convert: fn(f32) -> f32) -> Option<Spread> {
        match self.values(spec, at)? {
            &[Some(p10), Some(p25), Some(p50), Some(p75), Some(p90)] => Some(Spread {
                p10: convert(p10),
                p25: convert(p25),
                p50: convert(p50),
                p75: convert(p75),
                p90: convert(p90),
            }),
            _ => None,
        }
    }

    /// The only value of a parameter that is kept at one level.
    fn single(&self, spec: &Spec, at: UnixTime) -> Option<f32> {
        self.values(spec, at)?.first().copied().flatten()
    }

    fn hour(&self, at: UnixTime) -> Hour {
        let celsius = |k: f32| k - KELVIN;
        let same = |v: f32| v;
        // The files go a little over 1 in fog.
        let share = |v: f32| v.min(1.0);
        let chance = |spec| self.single(spec, at).and_then(|p| Probability::clamped(p.into()));
        Hour {
            at,
            temp_c: self.spread(&param::TEMPERATURE, at, celsius),
            feels_c: self.spread(&param::FEELS_LIKE, at, celsius),
            rain: self.values(&param::RAIN, at).and_then(|v| odds(&param::RAIN, v)),
            snow: chance(&param::SNOW),
            lightning: chance(&param::LIGHTNING),
            wind_ms: self.spread(&param::WIND, at, same),
            gust_ms: self.spread(&param::GUST, at, same),
            wind_from_deg: self.single(&param::WIND_DIRECTION, at),
            humidity: self.spread(&param::HUMIDITY, at, share),
            cloud: self.spread(&param::CLOUD, at, share),
            low_cloud: self.spread(&param::LOW_CLOUD, at, share),
            visibility_m: self.spread(&param::VISIBILITY, at, same),
            pressure_hpa: self.single(&param::PRESSURE, at).map(|pa| pa / 100.0),
            uv: self.single(&param::UV, at),
        }
    }

    /// Every hour from `from` to the last one with a temperature. Gaps in between stay in, as unknown.
    fn hours(&self, from: UnixTime) -> Vec<Hour> {
        let last = self.0.get(param::TEMPERATURE.param).and_then(|row| row.keys().last().copied());
        let hours = last.map_or(0, |last| last.since(from) / HOUR + 1);
        (0..hours).map(|h| self.hour(from.plus(h * HOUR))).collect()
    }

    /// The longer windows, straight from the files that are about them.
    fn windows(&self) -> Vec<WindowOdds> {
        let longer = SPECS.into_iter().filter(|s| s.period_h > 1);
        let rows = longer.filter_map(|spec| Some((spec, self.0.get(spec.param)?)));
        rows.flat_map(|(spec, row)| row.values().filter_map(|step| window(spec, step))).collect()
    }
}

/// A file's valid time is the END of the period it covers.
fn start(spec: &Spec, valid: UnixTime) -> UnixTime {
    valid.plus(-i64::from(spec.period_h) * HOUR)
}

/// The rain odds of a period, as published.
pub fn window(spec: &Spec, step: &Step) -> Option<WindowOdds> {
    let window = Between::new(start(spec, step.valid), step.valid);
    odds(spec, &step.values).map(|odds| WindowOdds { window, odds, issued_at: step.blend })
}

fn odds(spec: &Spec, values: &[Option<f32>]) -> Option<RainOdds> {
    // Thresholds are in metres. Rounding gives 0.1 rather than 0.099999994.
    let mm = |metres: f32| (metres * 1e6).round() / 1e3;
    let curve = spec.levels.iter().zip(values).filter_map(|(level, p)| Some((mm(*level), (*p)?)));
    RainOdds::new(spec.period_h, curve.collect())
}

/// Inputs that some of the next 24 hours lack.
fn missing(hours: &[Hour]) -> Vec<Input> {
    type Has = fn(&Hour) -> bool;
    let inputs: [(Input, Has); 14] = [
        (Input::Temperature, |h| h.temp_c.is_some()),
        (Input::FeelsLike, |h| h.feels_c.is_some()),
        (Input::Rain, |h| h.rain.is_some()),
        (Input::Snow, |h| h.snow.is_some()),
        (Input::Lightning, |h| h.lightning.is_some()),
        (Input::Wind, |h| h.wind_ms.is_some()),
        (Input::Gusts, |h| h.gust_ms.is_some()),
        (Input::WindDirection, |h| h.wind_from_deg.is_some()),
        (Input::Humidity, |h| h.humidity.is_some()),
        (Input::Cloud, |h| h.cloud.is_some()),
        (Input::Cloud, |h| h.low_cloud.is_some()),
        (Input::Visibility, |h| h.visibility_m.is_some()),
        (Input::Pressure, |h| h.pressure_hpa.is_some()),
        (Input::Uv, |h| h.uv.is_some()),
    ];
    let lacking = inputs.into_iter().filter(|(_, has)| !hours.iter().take(24).all(has));
    let mut missing: Vec<_> = lacking.map(|(input, _)| input).collect();
    missing.dedup();
    missing
}

/// The Registry of Open Data on AWS says of both spot products (read in December 2026): "This product is licensed
/// under CC BY-SA", and links to version 4.0.
pub fn source() -> Source {
    Source {
        id: "met-office-spot".into(),
        name: "Met Office blended UK forecast".into(),
        credit: "British Crown copyright, the Met Office, licensed under CC BY-SA 4.0".into(),
        licence: "CC BY-SA 4.0".into(),
        licence_url: "https://creativecommons.org/licenses/by-sa/4.0/".into(),
        url: "https://registry.opendata.aws/met-office-bpf-uk-spot-percentiles/".into(),
        class: LicenceClass::ShareAlike,
        modified: true,
    }
}
