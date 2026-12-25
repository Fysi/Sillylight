//! The stand-in for a region's own forecast: the Met Office's models as they come, hour by hour. Nothing in it is
//! corrected or blended, and it says so.

use crate::{
    credits::credits,
    dataset::Dataset,
    model::{Column, Model},
    odds::share_of_members,
    store::Held,
    table::Table,
};
use sl_core::{
    Cell, Hour, Input, NearForecast, RainEvent, RainOdds, Site, Spread, UnixTime, distance_km, time::HOUR,
};

/// Amounts of rain in an hour whose chance is worked out, in hundredths of a millimetre.
const RAIN_AMOUNTS_E2: [u16; 8] = [10, 20, 50, 100, 200, 400, 800, 1600];

/// `None` when the tables say nothing about this hour, or not how high the place is.
pub(crate) fn compose(held: &Held, asked: Cell, now: UnixTime) -> Option<NearForecast> {
    let (detail, rain) = (held.get(&Dataset::UkDetail)?, held.get(&Dataset::UkRain));
    let times = (0_i64..).take(Dataset::UkDetail.steps()).map(|n| now.hour_floor().plus(n * HOUR));
    // The detail stops at five and a half days, and rain alone is no forecast.
    let hours: Vec<Hour> =
        times.map(|at| hour(detail, rain, at)).take_while(|hour| hour.temp_c.is_some()).collect();
    if hours.is_empty() {
        return None;
    }
    let rain = rain.filter(|_| hours.iter().any(|hour| hour.rain.is_some()));
    let used = [Some(detail), rain].into_iter().flatten();
    let runs = || used.clone().filter_map(Table::newest_run);
    Some(NearForecast {
        site: Site {
            id: Model::UkMean.id().to_owned(),
            name: None,
            distance_km: distance_km(asked.centre(), detail.grid_point) as f32,
            altitude_m: detail.altitude_m?,
        },
        issued_at: runs().max()?,
        oldest_at: runs().min()?,
        calibrated: false,
        missing: missing(&hours),
        hours,
        windows: Vec::new(),
        sources: credits(used.flat_map(Table::models)),
    })
}

fn hour(detail: &Table, rain: Option<&Table>, at: UnixTime) -> Hour {
    // Gusts and rain are for the hour that ends at each time, so for this hour they stand at the next one.
    let end = at.plus(HOUR);
    let value = |column, time| detail.value(Model::UkMean, column, time);
    let spread = |mean, sd, time, scale: f64, highest: f64| {
        Some(bell_curve(value(mean, time)? * scale, value(sd, time)? * scale, highest))
    };
    let share = |mean, sd| spread(mean, sd, at, 0.01, 1.0);
    Hour {
        temp_c: value(Column::Temperature, at)
            .zip(value(Column::TemperatureSpread, at))
            .map(|(mean, sd)| percentiles(mean, sd)),
        rain: rain.and_then(|table| rain_odds(&table.member_rain(Model::UkGlobalMembers, end))),
        wind_ms: spread(Column::Wind, Column::WindSpread, at, 1.0, f64::MAX),
        gust_ms: spread(Column::Gust, Column::GustSpread, end, 1.0, f64::MAX),
        wind_from_deg: value(Column::WindFrom, at).map(|degrees| (degrees % 360.0) as f32),
        humidity: share(Column::Humidity, Column::HumiditySpread),
        cloud: share(Column::Cloud, Column::CloudSpread),
        low_cloud: share(Column::LowCloud, Column::LowCloudSpread),
        visibility_m: spread(Column::Visibility, Column::VisibilitySpread, at, 1.0, f64::MAX),
        pressure_hpa: value(Column::Pressure, at).map(|hpa| hpa as f32),
        ..Hour::empty(at)
    }
}

/// The API gives the mean and the standard deviation of the model's members. Their percentiles assume a bell
/// curve. With three members they are close together, which is one reason why this forecast is marked as raw.
fn percentiles(mean: f64, sd: f64) -> Spread {
    let at = |sigmas: f64| (mean + sigmas * sd) as f32;
    Spread { p10: at(-1.281_552), p25: at(-0.674_490), p50: at(0.0), p75: at(0.674_490), p90: at(1.281_552) }
}

/// For what cannot go below zero or above `highest`.
fn bell_curve(mean: f64, sd: f64, highest: f64) -> Spread {
    let Spread { p10, p25, p50, p75, p90 } = percentiles(mean, sd);
    let [p10, p25, p50, p75, p90] = [p10, p25, p50, p75, p90].map(|v| v.clamp(0.0, highest as f32));
    Spread { p10, p25, p50, p75, p90 }
}

/// Plain shares of the members, with nothing done to them.
fn rain_odds(members: &[Option<f32>]) -> Option<RainOdds> {
    let point = |min_mm_e2: u16| {
        let event = RainEvent { min_mm_e2, period_h: 1 };
        Some((event.min_mm() as f32, share_of_members(members, event)? as f32))
    };
    RainOdds::new(1, RAIN_AMOUNTS_E2.into_iter().map(point).collect::<Option<_>>()?)
}

fn missing(hours: &[Hour]) -> Vec<Input> {
    let nowhere = |has: fn(&Hour) -> bool| !hours.iter().any(has);
    let absent = [
        (Input::Temperature, nowhere(|h| h.temp_c.is_some())),
        (Input::FeelsLike, nowhere(|h| h.feels_c.is_some())),
        (Input::Rain, nowhere(|h| h.rain.is_some())),
        (Input::Snow, nowhere(|h| h.snow.is_some())),
        (Input::Lightning, nowhere(|h| h.lightning.is_some())),
        (Input::Wind, nowhere(|h| h.wind_ms.is_some())),
        (Input::Gusts, nowhere(|h| h.gust_ms.is_some())),
        (Input::WindDirection, nowhere(|h| h.wind_from_deg.is_some())),
        (Input::Humidity, nowhere(|h| h.humidity.is_some())),
        (Input::Cloud, nowhere(|h| h.cloud.is_some())),
        (Input::Visibility, nowhere(|h| h.visibility_m.is_some())),
        (Input::Pressure, nowhere(|h| h.pressure_hpa.is_some())),
        (Input::Uv, nowhere(|h| h.uv.is_some())),
    ];
    absent.into_iter().filter(|(_, absent)| *absent).map(|(input, _)| input).collect()
}
