//! The global sources behind the two-week outlook.

use crate::{Between, Cell, Job, NearForecast, Outlook, Ports, Result, UnixTime, Versions};
use async_trait::async_trait;

#[async_trait]
pub trait OutlookSource: Send + Sync {
    /// Serves what is stored, however old, and queues a refresh when a newer run should exist. Fetches in line
    /// only when nothing is stored, and answers [`crate::Error::Busy`] while another request does the fetching.
    ///
    /// `country` is the caller's two-letter code, because Google's terms leave some countries out. They get a
    /// blend without WeatherNext 3. `None` means nobody knows, which counts as left out.
    async fn outlook(
        &self,
        ports: &Ports,
        cell: Cell,
        country: Option<&str>,
        now: UnixTime,
    ) -> Result<Outlook>;

    /// Hourly values from a raw model, for when a region's own forecast is missing or too old: `calibrated` is
    /// false and there are no windows. Never blended, never WeatherNext 3.
    async fn near(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Result<NearForecast>;

    /// Global ensemble members, for moments beyond the region's own ensemble. Never WeatherNext 3. Serves what
    /// is stored, and queues a refresh, within the same allowances, when nothing is or a newer run should exist.
    async fn versions(
        &self,
        ports: &Ports,
        cell: Cell,
        window: Between,
        now: UnixTime,
    ) -> Result<Option<Versions>>;

    async fn refresh(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Result<()>;

    /// How often the part that fares worst has failed in a row, for `/healthz`. What failed more than a day ago does
    /// not count, because nobody may have asked since.
    async fn failures_in_a_row(&self, ports: &Ports, now: UnixTime) -> Result<u32>;

    /// Deletes every stored WeatherNext 3 value and every stored blend that has one in it.
    async fn purge_weathernext(&self, ports: &Ports) -> Result<()>;

    /// Called every few minutes. Returns what is due now: a purge while WeatherNext 3 is switched off and
    /// anything of it is still stored, and clearing out old rows. A returned job may never run, so return it
    /// again until it has.
    async fn plan_jobs(&self, ports: &Ports, now: UnixTime) -> Result<Vec<Job>>;
}
