//! `sl_core::ports` on Cloudflare's bindings.
//!
//! Each call looks its binding up, so a missing one is an error on the routes that need it and not a dead Worker.
//! Cloudflare's own error texts can quote a key or a URL, so they are replaced by fixed ones here.

mod blobs;
mod cache;
mod db;
mod internet;
mod limiter;
mod queue;
mod system;
mod telemetry;

pub use {queue::Jobs, telemetry::Logs};

use sl_core::Ports;
use worker::Env;

pub fn ports(env: &Env) -> Ports {
    Ports {
        clock: Box::new(system::System),
        ids: Box::new(system::System),
        http: Box::new(internet::Internet),
        cache: Box::new(cache::Kv(env.clone())),
        blobs: Box::new(blobs::R2(env.clone())),
        db: Box::new(db::D1(env.clone())),
        queue: Box::new(queue::Jobs(env.clone())),
        limiter: Box::new(limiter::Limiter(env.clone())),
        telemetry: Box::new(Logs::new(env)),
    }
}
