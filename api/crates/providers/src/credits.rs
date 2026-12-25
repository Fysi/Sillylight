//! Who made each model, and the exact words their licences ask for.

use crate::model::Model;
use sl_core::{LicenceClass, Source};

const CC_BY: (&str, &str) = ("CC BY 4.0", "https://creativecommons.org/licenses/by/4.0/");

/// The service that everything comes through.
fn open_meteo() -> Source {
    Source {
        id: "open-meteo".into(),
        name: "Open-Meteo".into(),
        credit: "Weather data by Open-Meteo.com".into(),
        licence: CC_BY.0.into(),
        licence_url: CC_BY.1.into(),
        url: "https://open-meteo.com/".into(),
        class: LicenceClass::Open,
        modified: true,
    }
}

pub(crate) fn source_of(model: Model) -> Source {
    match model {
        Model::IfsMean | Model::IfsMembers | Model::AifsMean | Model::AifsMembers => Source {
            id: "ecmwf".into(),
            name: "ECMWF ensembles (IFS and AIFS)".into(),
            credit: "© European Centre for Medium-Range Weather Forecasts (ECMWF), www.ecmwf.int. ECMWF does not \
                     accept any liability whatsoever for any error or omission in the data, their availability, \
                     or for any loss or damage arising from their use."
                .into(),
            licence: CC_BY.0.into(),
            licence_url: CC_BY.1.into(),
            url: "https://www.ecmwf.int/en/forecasts/datasets/open-data".into(),
            class: LicenceClass::Open,
            modified: true,
        },
        Model::GefsMean | Model::GefsMembers => Source {
            id: "noaa-gefs".into(),
            name: "NOAA Global Ensemble Forecast System".into(),
            credit: "NOAA National Centers for Environmental Prediction".into(),
            licence: "Public domain".into(),
            licence_url: "https://www.weather.gov/disclaimer".into(),
            url: "https://www.ncei.noaa.gov/products/weather-climate-models/global-ensemble-forecast".into(),
            class: LicenceClass::Open,
            modified: true,
        },
        // Section 4(b) of the terms asks for the product and this sentence, word for word. Read on 25 December
        // 2026 in the version of 3 September 2026.
        Model::WeatherNext => Source {
            id: "weathernext".into(),
            name: "Google WeatherNext 3".into(),
            credit: "Google WeatherNext 3, accessed through Open-Meteo. © 2024-6 Google LLC, whose machine \
                     learning models were used to create the experimental data made available under the following \
                     licence terms https://storage.googleapis.com/weathernext-public/terms-of-use.pdf. This data \
                     is intended for experimental modelling only and is not intended, validated, or approved for \
                     real world use."
                .into(),
            licence: "GDM Real-Time Weather Forecasting Experimental Data Terms of Use".into(),
            licence_url: "https://storage.googleapis.com/weathernext-public/terms-of-use.pdf".into(),
            url: "https://developers.google.com/weathernext".into(),
            class: LicenceClass::WeatherNext,
            modified: true,
        },
        Model::UkMean | Model::UkGlobalMembers => Source {
            id: "met-office-ensemble".into(),
            name: "Met Office ensembles (MOGREPS)".into(),
            credit: "© British Crown copyright, the Met Office".into(),
            licence: "CC BY-SA 4.0".into(),
            licence_url: "https://creativecommons.org/licenses/by-sa/4.0/".into(),
            url: "https://www.metoffice.gov.uk/".into(),
            class: LicenceClass::ShareAlike,
            modified: true,
        },
    }
}

/// Everybody to thank for `models`, Open-Meteo first. Nobody when there are none.
pub(crate) fn credits(models: impl IntoIterator<Item = Model>) -> Vec<Source> {
    let mut list = Vec::new();
    for model in models {
        sl_core::source::credit(&mut list, [open_meteo(), source_of(model)]);
    }
    list
}
