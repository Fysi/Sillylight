use crate::blend::{OtherValue, Quantity};
use crate::chance::{RainAmount, members_chance};
use crate::model::{Model, Stat, Variable};
use crate::response::Forecast;

/// Distance from the mean to the 10th or 90th percentile of a bell curve, in standard deviations.
const P90_SIGMAS: f64 = 1.281_552;

/// What every model except WeatherNext 3 says about one quantity at one time.
///
/// `RainChance` is for the six hours ending at `time` and comes from members, so it needs a
/// six-hourly forecast. Everything else comes from the mean models.
pub fn others_at(quantity: Quantity, time: i64, forecasts: &[&Forecast]) -> Vec<OtherValue> {
    let mut found: Vec<OtherValue> = Vec::new();
    for forecast in forecasts {
        for model in Model::ALL {
            let value = one(quantity, time, forecast, model);
            found.extend(value.and_then(|v| OtherValue::new(model, v)));
        }
    }
    found
}

fn one(quantity: Quantity, time: i64, forecast: &Forecast, model: Model) -> Option<f64> {
    let is_members = model.members() > 1;
    if quantity == Quantity::RainChance {
        return (is_members && forecast.step_secs() == 21_600)
            .then(|| forecast.members(model, Variable::Precipitation, time))
            .and_then(|values| members_chance(&values, RainAmount::HALF_MM));
    }
    if is_members {
        return None;
    }
    let main = |v| forecast.value(model, v, Stat::Main, time);
    let low_high = |sigmas: f64| {
        let spread = forecast.value(model, Variable::Temperature, Stat::Spread, time)?;
        Some(main(Variable::Temperature)? + sigmas * spread)
    };
    match quantity {
        Quantity::Temperature => main(Variable::Temperature),
        Quantity::TemperatureLow => low_high(-P90_SIGMAS),
        Quantity::TemperatureHigh => low_high(P90_SIGMAS),
        Quantity::DewPoint => main(Variable::DewPoint),
        Quantity::WindSpeed => forecast.mean_wind_speed(model, time),
        Quantity::WindDirection => main(Variable::WindDirection),
        Quantity::CloudCover => main(Variable::CloudCover),
        Quantity::PressureMsl => main(Variable::PressureMsl),
        Quantity::ShortwaveRadiation => main(Variable::ShortwaveRadiation),
        Quantity::RainChance => None,
    }
}
