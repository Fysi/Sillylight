//! What a country has to provide. The rest of the code knows no country by name.

use crate::{
    Between, Bounds, Cell, ExactPin, FrostRecord, LocalClock, NearForecast, PatchMaker, Ports, RadarLook,
    Receipts, Result, Source, UnixTime, Versions, Warnings,
};
use async_trait::async_trait;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RegionInfo {
    /// Short and stable, such as `gb`.
    pub id: &'static str,
    pub name: &'static str,
    /// A box around it. [`Region::covers`] decides about what is inside.
    pub bounds: Bounds,
    /// IANA name, for clients to show local times.
    pub time_zone: &'static str,
    pub default_locale: &'static str,
    /// The official warnings page.
    pub warnings_url: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub name: String,
    pub kind: PlaceKind,
    /// Already rounded.
    pub cell: Cell,
    /// The middle of a postcode, so that a patch preview opens on the right street. It goes back to whoever
    /// typed the postcode and nowhere else. `None` for anything bigger.
    pub centre: Option<ExactPin>,
}

/// A list, with the credit its sources ask for.
#[derive(Debug, Clone, PartialEq)]
pub struct Credited<T> {
    pub items: Vec<T>,
    pub sources: Vec<Source>,
}

// Not derived: that would ask for `T: Default`.
impl<T> Default for Credited<T> {
    fn default() -> Self {
        Self { items: Vec::new(), sources: Vec::new() }
    }
}

/// What a name or a code stands for.
///
/// - `postcode`: a whole postcode.
/// - `settlement`: a city, a town, a village or a part of one.
/// - `landmark`: a building, a park or another sight. Not used yet.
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

    /// Whether this country serves the place. Override it when the box holds somebody else's land.
    fn covers(&self, cell: Cell) -> bool {
        self.info().bounds.contains(cell.centre())
    }

    /// Finds places by name or postcode, best match first. The text may be a home postcode: never log it, cache
    /// it or put it in a URL.
    async fn find_places(&self, ports: &Ports, text: &str) -> Result<Credited<Place>>;

    /// The first days, from stored files only: this never waits for an upstream. An error when there is nothing
    /// or it is too old to show; the caller then falls back to [`crate::OutlookSource::near`].
    async fn forecast(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Result<NearForecast>;

    /// Never fails: when the check cannot be read, the status is `Stale` and the link is still there.
    async fn warnings(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Warnings;

    async fn radar(&self, _ports: &Ports, _cell: Cell, _now: UnixTime) -> Result<Option<RadarLook>> {
        Ok(None)
    }

    /// `None` when nobody kept track.
    async fn frost(&self, _ports: &Ports, _cell: Cell, _now: UnixTime) -> Result<Option<FrostRecord>> {
        Ok(None)
    }

    /// Called at every look at a moment. Queues the ensemble runs that [`Region::versions`] does not have yet.
    async fn gather_versions(
        &self,
        _ports: &Ports,
        _cell: Cell,
        _window: Between,
        _now: UnixTime,
    ) -> Result<()> {
        Ok(())
    }

    /// The window in each ensemble member, from the newest stored files only. `None` when it is too far ahead for
    /// the region's own ensemble, or not gathered yet.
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

    /// Dates to suggest near a place, soonest first.
    fn special_days(&self, _cell: Cell, _after: UnixTime) -> Credited<SpecialDay> {
        Credited::default()
    }

    /// Called every few minutes. Returns the jobs that are due now. A returned job may never run, so return it
    /// again until it has.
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
