//! The United Kingdom: everything about the weather that only Britain has.
//!
//! [`Gb`] is the whole country behind the [`Region`] trait. Requests read stored files only. Each part below owns
//! its own storage prefix, state keys and jobs, and [`Gb`] only passes calls on.

mod clock;
mod days;
mod jobs;
pub mod lidar;
mod places;
mod spot;
mod truth;
mod versions;
mod warnings;

use async_trait::async_trait;
use sl_core::{
    Between, Bounds, Cell, Error, FrostRecord, LocalClock, NearForecast, PatchMaker, Ports, RadarLook,
    Receipts, Region, Result, UnixTime, Versions, Warnings,
    region::{Credited, Place, RegionInfo, SpecialDay, Vital},
};

static INFO: RegionInfo = RegionInfo {
    id: "gb",
    name: "United Kingdom",
    // Scilly to Shetland, and Fermanagh to Lowestoft.
    bounds: Bounds { south: 49.8, west: -8.7, north: 60.95, east: 1.8 },
    time_zone: "Europe/London",
    default_locale: "en-GB",
    warnings_url: "https://weather.metoffice.gov.uk/warnings-and-advice/uk-warnings",
};

#[derive(Debug, Default)]
pub struct Gb {
    lidar: lidar::Lidar,
}

impl LocalClock for Gb {
    fn offset_secs(&self, t: UnixTime) -> i64 {
        clock::offset_secs(t)
    }
}

#[async_trait]
impl Region for Gb {
    fn info(&self) -> &RegionInfo {
        &INFO
    }

    /// Dublin and Dieppe are inside the box.
    fn covers(&self, cell: Cell) -> bool {
        INFO.bounds.contains(cell.centre()) && places::is_british(cell)
    }

    async fn find_places(&self, ports: &Ports, text: &str) -> Result<Credited<Place>> {
        places::find(ports, text).await
    }

    async fn forecast(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Result<NearForecast> {
        spot::forecast(ports, cell, now).await
    }

    async fn warnings(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Warnings {
        warnings::check(ports, cell, now).await
    }

    async fn radar(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Result<Option<RadarLook>> {
        truth::radar(ports, cell, now).await
    }

    async fn frost(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Result<Option<FrostRecord>> {
        truth::frost(ports, cell, now).await
    }

    async fn gather_versions(&self, ports: &Ports, cell: Cell, window: Between, now: UnixTime) -> Result<()> {
        versions::gather(ports, cell, window, now).await
    }

    async fn versions(
        &self,
        ports: &Ports,
        cell: Cell,
        window: Between,
        now: UnixTime,
    ) -> Result<Option<Versions>> {
        versions::stored(ports, cell, window, now).await
    }

    async fn receipts(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Result<Option<Receipts>> {
        truth::receipts(ports, cell, now).await
    }

    fn patch_maker(&self) -> Option<&dyn PatchMaker> {
        Some(&self.lidar)
    }

    fn special_days(&self, cell: Cell, after: UnixTime) -> Credited<SpecialDay> {
        days::special_days(cell, after)
    }

    async fn plan_jobs(&self, ports: &Ports, now: UnixTime) -> Result<Vec<serde_json::Value>> {
        jobs::plan(ports, now).await
    }

    async fn run_job(&self, ports: &Ports, job: serde_json::Value, now: UnixTime) -> Result<()> {
        let job = serde_json::from_value(job).map_err(|_| Error::InvalidInput("not a UK job"))?;
        jobs::run(ports, job, now).await
    }

    fn vitals(&self) -> &'static [Vital] {
        jobs::VITALS
    }
}
