//! What we ask Open-Meteo for, how often, and what it costs.
//!
//! | Request | Units | Runs a day | Units a day |
//! |---|---|---|---|
//! | Means | 1.93 | 2 | 3.9 |
//! | Rain | 15.2 | 2 | 30.4 |
//! | WeatherNext | 1.0 | 4 | 4.0 |
//!
//! So the outlook of one 0.25 degree square costs 18.1 units the first time and at most 38.3 a day while people
//! look at it. A full free quota of 10,000 units carries 261 such squares, and the half we allow ourselves 130.
//! The stand-in forecast costs 3.4 units per 0.1 degree square, and at most 20 a day, only while it is needed.

use crate::{
    model::{Column, Model, Shape},
    table::Table,
};
use serde::{Deserialize, Serialize};
use sl_core::{
    Cell, LatLon, UnixTime,
    time::{DAY, HOUR, MINUTE},
};

pub(crate) const SIX_HOURS: i64 = 6 * HOUR;

/// Everything that is fetched and stored together for one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Product {
    Outlook,
    /// The stand-in for a region's own forecast.
    Near,
}

impl Product {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Outlook => "outlook",
            Self::Near => "near",
        }
    }

    const fn datasets(self) -> &'static [Dataset] {
        match self {
            Self::Outlook => &[Dataset::Means, Dataset::Rain, Dataset::WeatherNext],
            Self::Near => &[Dataset::UkDetail, Dataset::UkRain],
        }
    }

    /// What to fetch and read, given whether WeatherNext 3 is switched on.
    pub fn wanted(self, weathernext: bool) -> impl Iterator<Item = Dataset> + Clone {
        self.datasets().iter().copied().filter(move |d| weathernext || *d != Dataset::WeatherNext)
    }

    /// Whether `dataset` is enough to answer with. WeatherNext 3 never is, and a forecast needs more than rain.
    pub fn can_answer_with(self, dataset: Dataset) -> bool {
        match self {
            Self::Outlook => matches!(dataset, Dataset::Means | Dataset::Rain),
            Self::Near => dataset == Dataset::UkDetail,
        }
    }

    /// Everyone in the same square shares one answer. A quarter degree is the grid of the global models. The
    /// stand-in is for the UK, where the weather differs more from valley to hill.
    pub fn place(self, cell: Cell) -> Cell {
        let step = match self {
            Self::Outlook => 0.25,
            Self::Near => 0.1,
        };
        let snap = |degrees: f64| (degrees / step).round() * step;
        let LatLon { lat, lon } = cell.centre();
        Cell::containing(LatLon { lat: snap(lat), lon: snap(lon) })
    }

    /// Places a day that nobody had asked about before. It slows down someone who walks the map: 100 new outlooks are
    /// a third of a day's allowance. It does not stop one who keeps coming back to them, because then they need as much
    /// as any place in use, and we cannot tell the two apart. With 30 other places in use that takes the whole
    /// allowance. What is stored is then served older, for three days at most, and new places are refused. Our
    /// judgement.
    pub const fn new_places_a_day(self) -> f64 {
        match self {
            Self::Outlook => 100.0,
            Self::Near => 300.0,
        }
    }
}

/// One request to Open-Meteo, stored as one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum Dataset {
    /// Temperature, wind, cloud and sunshine from three open systems.
    Means,
    /// Rain in six-hour steps from every member of the same three.
    Rain,
    /// Google's, private. It travels alone, so that stopping it cannot disturb the others.
    WeatherNext,
    /// The Met Office's 2 km model.
    UkDetail,
    /// Hourly rain from the 18 members of the Met Office's global model. The 2 km one has 3, too few for a chance.
    UkRain,
}

/// When runs come and which are worth paying for.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timing {
    /// Only runs at multiples of this count. ECMWF's 06 and 18 UTC ensemble runs stop at day 6, so after them the
    /// later days still come from the run before.
    pub run_every: i64,
    /// How much newer than ours a run must be.
    pub fetch_every: i64,
    /// How long after its start a run has reached all of Open-Meteo's servers. Measured for one run of each.
    pub ready_after: i64,
}

/// A run that some systems are still missing from is taken without them once it is this old. The last one, ECMWF's
/// IFS, normally comes after 11 hours.
const PATIENCE: i64 = 13 * HOUR;

impl Dataset {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Means => "means",
            Self::Rain => "rain",
            Self::WeatherNext => "weathernext",
            Self::UkDetail => "uk-detail",
            Self::UkRain => "uk-rain",
        }
    }

    pub const fn models(self) -> &'static [Model] {
        match self {
            Self::Means => &[Model::IfsMean, Model::AifsMean, Model::GefsMean],
            Self::Rain => &[Model::IfsMembers, Model::AifsMembers, Model::GefsMembers],
            Self::WeatherNext => &[Model::WeatherNext],
            Self::UkDetail => &[Model::UkMean],
            Self::UkRain => &[Model::UkGlobalMembers],
        }
    }

    pub const fn columns(self) -> &'static [Column] {
        use Column as C;
        match self {
            Self::Means => {
                &[C::Temperature, C::TemperatureSpread, C::Wind, C::WindSpread, C::Cloud, C::Sunshine]
            }
            Self::Rain | Self::UkRain => &[C::Rain],
            Self::WeatherNext => &[
                C::TemperatureP10,
                C::TemperatureP90,
                C::Wind,
                C::Cloud,
                C::RainP10,
                C::RainP25,
                C::RainP50,
                C::RainP75,
                C::RainP90,
            ],
            Self::UkDetail => &[
                C::Temperature,
                C::TemperatureSpread,
                C::Wind,
                C::WindSpread,
                C::Gust,
                C::GustSpread,
                C::WindFrom,
                C::Humidity,
                C::HumiditySpread,
                C::Cloud,
                C::CloudSpread,
                C::LowCloud,
                C::LowCloudSpread,
                C::Visibility,
                C::VisibilitySpread,
                C::Pressure,
            ],
        }
    }

    /// Calendar days, today included. The outlook promises 14, and an answer from late yesterday must still hold
    /// all of them. Six-hour rain carries the time it ends at, so its last value has the date after.
    const fn days(self) -> u16 {
        match self {
            Self::Means | Self::WeatherNext => 15,
            Self::Rain => 16,
            Self::UkDetail | Self::UkRain => 6,
        }
    }

    pub const fn step_secs(self) -> i64 {
        match self {
            Self::Rain => SIX_HOURS,
            _ => HOUR,
        }
    }

    /// How many times the answer must hold.
    pub fn steps(self) -> usize {
        usize::try_from(i64::from(self.days()) * DAY / self.step_secs()).unwrap_or(0)
    }

    /// The price in Open-Meteo's own units, as its `X-RateLimit-Cost` header reports it. Every member is charged
    /// as a variable of its own, ten variables or 14 days are the least you pay for, and one unit is the minimum.
    pub fn units(self) -> f64 {
        let members: u32 = self.models().iter().map(|m| u32::from(m.members())).sum();
        let variables = self.columns().iter().map(|_| f64::from(members)).sum::<f64>();
        (variables / 10.0 * (f64::from(self.days()) / 14.0).max(1.0)).max(1.0)
    }

    pub const fn timing(self) -> Timing {
        match self {
            Self::Means | Self::Rain => {
                Timing { run_every: 12 * HOUR, fetch_every: 12 * HOUR, ready_after: 11 * HOUR + 12 * MINUTE }
            }
            Self::WeatherNext | Self::UkRain => {
                Timing { run_every: 6 * HOUR, fetch_every: 6 * HOUR, ready_after: 9 * HOUR + 40 * MINUTE }
            }
            Self::UkDetail => {
                Timing { run_every: HOUR, fetch_every: 3 * HOUR, ready_after: 4 * HOUR + 15 * MINUTE }
            }
        }
    }

    /// How long an answer is kept, which is how old is too old. Three days on, an outlook is still a fair guide to
    /// the days after, with its age beside it. The stand-in replaces a forecast for being over 12 hours old, so it
    /// is not kept for longer than that. Both are our judgement.
    pub const fn keep_secs(self) -> u32 {
        match self {
            Self::Means | Self::Rain | Self::WeatherNext => 3 * 24 * 3600,
            Self::UkDetail | Self::UkRain => 12 * 3600,
        }
    }

    /// Whether a newer run of any system should be out by now, by the clock alone.
    pub fn is_due(self, held: Option<&Table>, now: UnixTime) -> bool {
        let Some(oldest) = held.and_then(Table::oldest_run) else { return true };
        let Timing { fetch_every, ready_after, .. } = self.timing();
        now >= oldest.plus(fetch_every + ready_after)
    }

    /// Whether the runs that are out now are worth paying for. With nothing in hand any run is. Otherwise some
    /// system must have a newer one, and the rest must have caught up with it or be very late. Buying the same runs
    /// twice is impossible, because ours are on record.
    pub fn is_worth_fetching(self, held: Option<&Table>, out: &[(Model, UnixTime)], now: UnixTime) -> bool {
        let Some(held) = held else { return true };
        let Some(newest) = out.iter().map(|(_, run)| *run).max() else { return false };
        let any_newer = out.iter().any(|(model, run)| {
            held.run_of(*model).is_none_or(|ours| run.since(ours) >= self.timing().fetch_every)
        });
        let all_there = out.iter().all(|(_, run)| *run == newest);
        any_newer && (all_there || now >= newest.plus(PATIENCE))
    }

    /// The path and query. Names and numbers only, so nothing needs escaping.
    pub fn query(self, place: Cell) -> String {
        let LatLon { lat, lon } = place.centre();
        let models: Vec<&str> = self.models().iter().map(|m| m.id()).collect();
        let columns: Vec<&str> = self.columns().iter().map(|c| c.shape().name).collect();
        let mut query = format!(
            "/v1/ensemble?latitude={lat:.2}&longitude={lon:.2}&models={}&hourly={}&forecast_days={}\
             &timeformat=unixtime&timezone=GMT&wind_speed_unit=ms",
            models.join(","),
            columns.join(","),
            self.days(),
        );
        if self.step_secs() == SIX_HOURS {
            // Rain becomes the exact total of the six hours that end at each time.
            query.push_str("&temporal_resolution=hourly_6");
        }
        query
    }

    /// Reads a name such as `precipitation_member07_ecmwf_ifs025_ensemble`. With only one model asked for, its id
    /// is left off. `None` for anything we did not ask for.
    pub fn parse_name(self, name: &str) -> Option<(Model, Column, u8)> {
        let (model, rest) = match self.models() {
            [only] => (*only, name),
            many => many
                .iter()
                .find_map(|model| Some((*model, name.strip_suffix(model.id())?.strip_suffix('_')?)))?,
        };
        let (rest, member) = match rest.rsplit_once("_member") {
            Some((rest, number)) => (rest, number.parse().ok().filter(|n| (1..model.members()).contains(n))?),
            None => (rest, 0),
        };
        let column = self.columns().iter().find(|c| {
            let Shape { name, .. } = c.shape();
            name == rest
        })?;
        Some((model, *column, member))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `X-RateLimit-Cost` headers that came with the recorded answers in `tests/fixtures`.
    #[test]
    fn we_reckon_the_price_that_was_charged() {
        let charged = [
            (Dataset::Means, 1.928_571_3),
            (Dataset::Rain, 15.200_001),
            (Dataset::WeatherNext, 1.0),
            (Dataset::UkDetail, 1.6),
            (Dataset::UkRain, 1.8),
        ];
        for (dataset, units) in charged {
            assert!((dataset.units() - units).abs() < 1e-3, "{dataset:?} {}", dataset.units());
        }
    }

    /// The numbers in this module's own documentation.
    #[test]
    fn what_a_place_costs_and_how_many_the_free_quota_carries() {
        let day = |product: Product| -> f64 {
            let a_day = |d: &Dataset| d.units() * (DAY / d.timing().fetch_every) as f64;
            product.datasets().iter().map(a_day).sum()
        };
        let first: f64 = Product::Outlook.datasets().iter().map(|d| d.units()).sum();
        assert_eq!(format!("{first:.1} {:.1}", day(Product::Outlook)), "18.1 38.3");
        assert_eq!([10_000.0, 5_000.0].map(|quota| (quota / day(Product::Outlook)).floor()), [261.0, 130.0]);
        assert_eq!(format!("{:.1}", day(Product::Near)), "20.0");
    }

    #[test]
    fn only_names_we_asked_for_are_read() {
        let read = |name| Dataset::Rain.parse_name(name);
        assert_eq!(read("precipitation_ecmwf_ifs025_ensemble"), Some((Model::IfsMembers, Column::Rain, 0)));
        assert_eq!(
            read("precipitation_member30_ncep_gefs_seamless"),
            Some((Model::GefsMembers, Column::Rain, 30))
        );
        for name in [
            "precipitation",
            "precipitation_member31_ncep_gefs_seamless",
            "precipitation_member00_ncep_gefs_seamless",
            "precipitation_memberx_ncep_gefs_seamless",
            "precipitation_ukmo_global_ensemble_20km",
            "snowfall_ncep_gefs_seamless",
        ] {
            assert_eq!(read(name), None, "{name}");
        }
        let alone = Dataset::WeatherNext.parse_name("precipitation_p90");
        assert_eq!(alone, Some((Model::WeatherNext, Column::RainP90, 0)));
    }

    #[test]
    fn places_snap_to_their_squares() {
        // Edinburgh Castle.
        let castle = Cell::parse("55.95", "-3.20").unwrap();
        assert_eq!(Product::Outlook.place(castle).key(), "56.00,-3.25");
        assert_eq!(Product::Near.place(castle).key(), "56.00,-3.20");
        for product in [Product::Outlook, Product::Near] {
            let place = product.place(castle);
            assert_eq!(product.place(place), place, "snapping twice changes nothing");
        }
    }
}
