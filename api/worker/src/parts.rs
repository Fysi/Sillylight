//! What the service is made of: its countries, their words and its global models.

use crate::platform;
use sl_api::{App, Limits, Parts};
use sl_locale_en_gb::EnGb;
use sl_providers::{OpenMeteo, Settings};
use sl_region_gb::Gb;
use worker::Env;

pub fn app(env: &Env) -> App {
    #[cfg_attr(not(feature = "made-up"), expect(unused_mut, reason = "only the made-up parts change it"))]
    let mut parts = Parts {
        ports: platform::ports(env),
        regions: vec![Box::new(Gb::default())],
        books: vec![Box::new(EnGb)],
        outlook: Box::new(OpenMeteo::new(settings(env))),
        limits: Limits::default(),
    };
    #[cfg(feature = "made-up")]
    crate::made_up::add(&mut parts);
    App::new(parts)
}

/// The host and its key are secrets, set only once there is a commercial plan. WeatherNext 3 needs a clear yes.
fn settings(env: &Env) -> Settings {
    let text = |name| env.var(name).ok().map(|value| value.to_string());
    Settings {
        host: text("OPEN_METEO_HOST"),
        key: text("OPEN_METEO_KEY"),
        weathernext: text("WN3_ENABLED").as_deref() == Some("true"),
    }
}
