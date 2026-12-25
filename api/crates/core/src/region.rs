//! What a country has to provide. The rest of the code knows no country by name.

use crate::{
    Between, Bounds, Cell, LocalClock, NearForecast, PatchMaker, Ports, RadarLook, Receipts, Result,
    UnixTime, Versions, Warnings,
};
use async_trait::async_trait;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RegionInfo {
    /// Short and stable, such as `gb`.
    pub id: &'static str,
    pub name: &'static str,
    pub bounds: Bounds,
    /// IANA name, for clients to show local times.
    pub time_zone: &'static str,
    pub default_locale: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub name: String,
    pub kind: PlaceKind,
    /// Already rounded.
    pub cell: Cell,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceKind {
    Postcode,
    Settlement,
    Landmark,
}

/// A date worth watching, such as a bank holiday.
#[derive(Debug, Clone, PartialEq)]
pub struct SpecialDay {
    /// Its name in the region's own language.
    pub name: String,
    /// Daytime hours.
    pub window: Between,
}

/// An input that must keep arriving. `/healthz` turns unhealthy when its state row gets older than this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vital {
    pub state_key: &'static str,
    pub max_age_secs: i64,
}

/// One country. Optional parts default to "not here", and every feature must cope with that.
#[async_trait]
pub trait Region: LocalClock {
    fn info(&self) -> &RegionInfo;

    /// Finds places by name or postcode. The text may be a home postcode: never log it, cache it or put it in
    /// a URL.
    async fn find_places(&self, ports: &Ports, text: &str) -> Result<Vec<Place>>;

    /// The first days, from stored files only: this never waits for an upstream.
    async fn forecast(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Result<NearForecast>;

    async fn warnings(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Result<Warnings>;

    async fn radar(&self, _ports: &Ports, _cell: Cell, _now: UnixTime) -> Result<Option<RadarLook>> {
        Ok(None)
    }

    /// Queues the work that makes [`Region::versions`] ready. Safe to call often.
    async fn gather_versions(
        &self,
        _ports: &Ports,
        _cell: Cell,
        _window: Between,
        _now: UnixTime,
    ) -> Result<()> {
        Ok(())
    }

    /// The window in each ensemble member, from stored files only. `None` when it is too far ahead for the
    /// region's own ensemble, or not gathered yet.
    async fn versions(
        &self,
        _ports: &Ports,
        _cell: Cell,
        _window: Between,
        _now: UnixTime,
    ) -> Result<Option<Versions>> {
        Ok(None)
    }

    async fn receipts(&self, _ports: &Ports, _cell: Cell, _now: UnixTime) -> Result<Option<Receipts>> {
        Ok(None)
    }

    fn patch_maker(&self) -> Option<&dyn PatchMaker> {
        None
    }

    /// Dates to suggest, soonest first.
    fn special_days(&self, _after: UnixTime) -> Vec<SpecialDay> {
        Vec::new()
    }

    /// Called every few minutes. Returns the jobs that are due now.
    async fn plan_jobs(&self, _ports: &Ports, _now: UnixTime) -> Result<Vec<serde_json::Value>> {
        Ok(Vec::new())
    }

    async fn run_job(&self, _ports: &Ports, _job: serde_json::Value, _now: UnixTime) -> Result<()> {
        Ok(())
    }

    fn vitals(&self) -> &'static [Vital] {
        &[]
    }
}
