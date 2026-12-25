//! The global sources behind the two-week outlook.

use crate::{Between, Cell, Outlook, Ports, Result, UnixTime, Versions};
use async_trait::async_trait;

#[async_trait]
pub trait OutlookSource: Send + Sync {
    /// Serves what is stored, however old, and queues a refresh when a newer run should exist. Fetches in line
    /// only when nothing is stored. `country` is the caller's two-letter code, because Google's terms leave
    /// some countries out; they get a blend without WeatherNext 3.
    async fn outlook(
        &self,
        ports: &Ports,
        cell: Cell,
        country: Option<&str>,
        now: UnixTime,
    ) -> Result<Outlook>;

    /// Global ensemble members, for moments beyond the region's own ensemble. Never WeatherNext 3.
    async fn versions(
        &self,
        ports: &Ports,
        cell: Cell,
        window: Between,
        now: UnixTime,
    ) -> Result<Option<Versions>>;

    async fn refresh(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Result<()>;

    /// Deletes every stored WeatherNext 3 value.
    async fn purge_weathernext(&self, ports: &Ports) -> Result<()>;
}
