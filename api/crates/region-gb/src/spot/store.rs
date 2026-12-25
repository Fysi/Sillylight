//! Where the forecast is kept: one object per parameter, a row that points at it, and the list of sites.

use super::upstream;
use serde::{Deserialize, Serialize};
use sl_core::{Error, Ports, Result, UnixTime};
use sl_metoffice::{
    param::Spec,
    series::{Header, Series},
    site::SiteTable,
};
use std::collections::BTreeMap;

const ROWS: &str = "gb.spot.series.";
const SITES: &str = "gb/spot/sites/";
/// Rows that must keep changing for the forecast to be alive.
pub const TEMPERATURE_ROW: &str = "gb.spot.series.temperature_at_screen_level";
pub const RAIN_ROW: &str = "gb.spot.series.precipitation_accumulation-PT01H";

/// What a parameter's row says. It repeats the object's header, which saves each request a read.
#[derive(Serialize, Deserialize)]
pub struct Stored {
    pub key: String,
    pub header: Header,
}

fn row(spec: &Spec) -> String {
    format!("{ROWS}{}", spec.param)
}

fn folder(spec: &Spec) -> String {
    format!("gb/spot/series/{}/", spec.param)
}

/// Every parameter that is stored, by name. A row that this version cannot read counts as absent: the next load
/// replaces it.
pub async fn all(ports: &Ports) -> Result<BTreeMap<String, Stored>> {
    let rows = ports.db.states(ROWS).await?;
    let read = |value: &str| serde_json::from_str::<Stored>(value).ok();
    Ok(rows.iter().filter_map(|s| read(&s.value)).map(|s| (s.header.param.clone(), s)).collect())
}

/// The whole object of one parameter.
pub async fn current(ports: &Ports, spec: &Spec) -> Result<Option<Series>> {
    let Some(state) = ports.db.state(&row(spec)).await? else { return Ok(None) };
    let Ok(stored) = serde_json::from_str::<Stored>(&state.value) else { return Ok(None) };
    let bytes = ports.blobs.get(&stored.key).await?;
    Ok(bytes.and_then(|b| Series::open(b.into()).ok()))
}

/// Stores a series under a new key and then makes it the current one.
pub async fn replace(ports: &Ports, spec: &Spec, series: Series, now: UnixTime) -> Result<()> {
    let key = format!("{}{}-{}", folder(spec), now.stamp(), ports.ids.new_id());
    let stored = Stored { key, header: series.header().clone() };
    let value = serde_json::to_string(&stored).map_err(|_| Error::Internal("spot row"))?;
    let bytes = series.into_bytes().map_err(upstream)?;
    ports.blobs.put(&stored.key, bytes.into()).await?;

    let before = ports.db.state(&row(spec)).await?;
    ports.db.set_state(&row(spec), &value, now).await?;

    // A request that read the old row a moment ago still wants its object, so that one stays until next time.
    let before = before.and_then(|s| serde_json::from_str::<Stored>(&s.value).ok()).map(|s| s.key);
    let mut old = ports.blobs.list(&folder(spec)).await?;
    old.retain(|key| *key != stored.key && Some(key) != before.as_ref());
    ports.blobs.delete(&old).await
}

/// The sites in row order. The name of a table is a hash of what is in it.
pub async fn sites(ports: &Ports, fingerprint: &str) -> Result<SiteTable> {
    let bytes = ports.blobs.get(&format!("{SITES}{fingerprint}")).await?;
    SiteTable::from_bytes(&bytes.ok_or(Error::Storage("spot sites"))?).map_err(upstream)
}

pub async fn keep_sites(ports: &Ports, sites: &SiteTable) -> Result<()> {
    ports.blobs.put(&format!("{SITES}{}", sites.fingerprint()), sites.to_bytes().into()).await
}

/// Every place there is a forecast for. `None` before anything is loaded.
#[allow(dead_code, reason = "for `truth`, which matches stations to forecast sites")]
pub async fn newest_sites(ports: &Ports) -> Result<Option<SiteTable>> {
    match all(ports).await?.values().next() {
        Some(stored) => sites(ports, &stored.header.site_table).await.map(Some),
        None => Ok(None),
    }
}

/// Deletes site lists that no parameter uses any more.
pub async fn tidy(ports: &Ports) -> Result<()> {
    let used = all(ports).await?;
    let mut old = ports.blobs.list(SITES).await?;
    old.retain(|key| !used.values().any(|s| key.ends_with(&s.header.site_table)));
    ports.blobs.delete(&old).await
}
