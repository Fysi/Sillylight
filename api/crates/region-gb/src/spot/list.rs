//! Finds the newest file for every hour we want.

use super::{Job, to_queue, upstream};
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use sl_core::{Fault, Ports, Result, UnixTime};
use sl_metoffice::{
    catalog::{Newest, base_times, list_base},
    param::{Product, SPECS, Spec, UV},
};

/// The Workers platform allows six connections at a time.
const PARALLEL: usize = 6;

/// The last two hours of a period can be missing until the first files of this clock hour are out.
const NOT_OUT_YET: usize = 2;

/// How much of the forecast a refresh covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    /// Every parameter, five days.
    All,
    /// The next hours of what is blended at least every three hours.
    Near,
}

impl Reach {
    /// Hours of base times to look through. UV and the longer rain windows are renewed only every six hours or so:
    /// looking back 5 hours has found 12 of 120 UV files, 8 hours found them all.
    fn look_back_h(self) -> i64 {
        match self {
            Self::All => 8,
            Self::Near => 3,
        }
    }

    fn includes(self, spec: &Spec) -> bool {
        self == Self::All || (spec.period_h <= 1 && spec.param != UV.param)
    }

    fn hours(self, spec: &Spec) -> usize {
        match self {
            Self::All => spec.hours().into(),
            Self::Near => 18,
        }
    }
}

/// Queues a load for every parameter that has files. Then fails if a folder could not be read, so that the job runs
/// again; loading the same files twice does no harm.
pub async fn list(ports: &Ports, reach: Reach, now: UnixTime) -> Result<()> {
    let (newest, unread) = newest(ports, reach, now).await;
    let (mut jobs, mut found) = (Vec::new(), 0);
    for spec in SPECS.into_iter().filter(|s| reach.includes(s)) {
        let hours = reach.hours(spec);
        let wanted = spec.valid_times(now.hour_floor()).take(hours);
        let files = newest.files(spec.product, spec.param, wanted);
        found += files.len();
        if files.len() + NOT_OUT_YET < hours {
            ports.telemetry.fault("gb.spot.short", &upstream(Fault::Incomplete(spec.param)));
        }
        if !files.is_empty() {
            jobs.push(to_queue(Job::Load { param: spec.param.to_owned(), reach, files })?);
        }
    }
    let found = i64::try_from(found).unwrap_or(i64::MAX);
    ports.telemetry.event("gb.spot.list", &[("found", found), ("unread", i64::from(unread))]);
    ports.queue.send(&jobs).await?;
    if unread == 0 { Ok(()) } else { Err(upstream(Fault::Incomplete("lists of files"))) }
}

/// What the folders of the last hours hold, and how many of them could not be read.
async fn newest(ports: &Ports, reach: Reach, now: UnixTime) -> (Newest, u32) {
    let products = [Product::Percentiles, Product::Probabilities];
    let bases = base_times(now, reach.look_back_h());
    let folders: Vec<_> = bases.flat_map(|base| products.map(|product| (product, base))).collect();
    let mut pages = stream::iter(folders)
        .map(|(product, base)| async move { list_base(&*ports.http, product, base).await })
        .buffer_unordered(PARALLEL);
    let (mut newest, mut unread) = (Newest::default(), 0);
    while let Some(page) = pages.next().await {
        match page {
            Ok(files) => files.into_iter().for_each(|(key, _)| newest.offer(key)),
            Err(_) => unread += 1,
        }
    }
    (newest, unread)
}
