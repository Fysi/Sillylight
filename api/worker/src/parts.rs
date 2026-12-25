//! What the service is made of: its countries, their words and its global models.

use crate::platform;
use sl_api::{App, Limits, Parts};
use sl_region_gb::Gb;
use sl_testkit::{TestOutlook, TestlandWords};
use worker::Env;

pub fn app(env: &Env) -> App {
    #[cfg_attr(not(feature = "made-up"), expect(unused_mut, reason = "only the made-up parts change it"))]
    let mut parts = Parts {
        ports: platform::ports(env),
        regions: vec![Box::new(Gb::default())],
        books: vec![Box::new(TestlandWords)],
        outlook: Box::new(TestOutlook { down: true }),
        limits: Limits::default(),
    };
    #[cfg(feature = "made-up")]
    crate::made_up::add(&mut parts);
    App::new(parts)
}
