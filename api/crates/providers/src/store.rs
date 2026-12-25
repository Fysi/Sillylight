//! Where answers are kept. Every row can be made again, and none holds a blend.

use crate::{
    dataset::{Dataset, Product},
    table::Table,
};
use futures_util::future::join_all;
use sl_core::{Cell, Error, Ports, Result};
use std::collections::BTreeMap;

/// What we have for one place.
pub(crate) type Held = BTreeMap<Dataset, Table>;

/// Raw WeatherNext 3 values live under this and nowhere else. Its own prefix is what makes them easy to delete. A row
/// also has copies of the open tables that its run is blended with.
const PRIVATE: &str = "weathernext/";

/// The most keys that one listing returns.
const LISTED: usize = 1000;

fn key(dataset: Dataset, place: Cell) -> String {
    match dataset {
        Dataset::WeatherNext => format!("{PRIVATE}v1/{}", place.key()),
        _ => format!("outlook/v1/{}/{}", dataset.name(), place.key()),
    }
}

/// A row that this version cannot read counts as absent.
pub(crate) async fn read(ports: &Ports, dataset: Dataset, place: Cell) -> Result<Option<Table>> {
    let row = ports.cache.get(&key(dataset, place)).await?;
    Ok(row.and_then(|row| serde_json::from_slice(&row).ok()))
}

pub(crate) async fn read_all(
    ports: &Ports,
    product: Product,
    place: Cell,
    weathernext: bool,
) -> Result<Held> {
    let datasets = product.wanted(weathernext);
    let rows = join_all(datasets.clone().map(|dataset| read(ports, dataset, place))).await;
    let mut held = Held::new();
    for (dataset, row) in datasets.zip(rows) {
        held.extend(row?.map(|table| (dataset, table)));
    }
    Ok(held)
}

pub(crate) async fn write(ports: &Ports, dataset: Dataset, place: Cell, table: &Table) -> Result<()> {
    let row = serde_json::to_vec(table).map_err(|_| Error::Internal("a table could not be stored"))?;
    ports.cache.put(&key(dataset, place), row.into(), dataset.keep_secs()).await
}

pub(crate) async fn has_weathernext(ports: &Ports) -> Result<bool> {
    Ok(!ports.cache.list(PRIVATE).await?.is_empty())
}

/// Deletes the raw values. No blend is ever stored, so nothing else has any of it.
pub(crate) async fn purge_weathernext(ports: &Ports) -> Result<()> {
    let keys = ports.cache.list(PRIVATE).await?;
    for outcome in join_all(keys.iter().map(|key| ports.cache.delete(key))).await {
        outcome?;
    }
    // One run of a Worker may only make so many calls. The queue brings the job back for the rest.
    if keys.len() < LISTED { Ok(()) } else { Err(Error::Busy { retry_after_secs: 60 }) }
}
