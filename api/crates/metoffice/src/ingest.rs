//! Turns the files of one parameter into one stored object.

use crate::catalog::SpotKey;
use crate::http::{Fetch, Origin};
use crate::param::Spec;
use crate::series::Builder;
use crate::site::SiteTable;
use crate::spot::{Axis, SpotFile};
use crate::{Error, Result};
use futures_util::{StreamExt, stream};

/// Result of [`ingest`].
pub struct Ingested {
    /// The object to store.
    pub object: Vec<u8>,
    /// Sites in row order, to be stored under its fingerprint.
    pub sites: SiteTable,
    /// Files that could not be used, with the reason. Their hours are marked missing.
    pub failed: Vec<(SpotKey, Error)>,
    /// Values clamped while packing. Should be zero.
    pub clamped: usize,
    /// Rows skipped because the site is not in the table. Should be zero.
    pub strangers: usize,
    /// Bytes downloaded.
    pub downloaded: usize,
}

/// Downloads `keys` (one parameter, ascending valid times) and builds the stored object.
///
/// Files are decoded as they arrive, so memory stays at the finished object plus `parallel` files.
/// Fails only if no file at all could be used; otherwise look at [`Ingested::failed`].
pub async fn ingest<F: Fetch>(
    fetch: &F,
    origin: &Origin,
    spec: &Spec,
    keys: &[SpotKey],
    parallel: usize,
) -> Result<Ingested> {
    if let Some(k) = keys.iter().find(|k| k.param != spec.param || k.product != spec.product) {
        return Err(Error::parse("matching parameter", &k.param));
    }
    let times: Vec<_> = keys.iter().map(|k| k.valid).collect();
    let mut arriving = stream::iter(keys)
        .map(|key| async move { (key, fetch.get(&origin.url(&key.path()), None).await) })
        .buffer_unordered(parallel.max(1));

    let mut state: Option<(Builder, SiteTable)> = None;
    let mut scratch = Vec::new();
    let mut failed = Vec::new();
    let (mut strangers, mut downloaded) = (0, 0);
    while let Some((key, body)) = arriving.next().await {
        let add = || -> Result<usize> {
            let bytes = body?.bytes;
            downloaded += bytes.len();
            let file = SpotFile::parse(&bytes, &mut scratch)?;
            if file.valid != key.valid {
                return Err(Error::Corrupt { what: "valid time" });
            }
            if state.is_none() {
                let sites = file.sites()?;
                let direction = match &file.axis {
                    Axis::Thresholds { direction, .. } => Some(*direction),
                    _ => None,
                };
                state = Some((Builder::new(spec.clone(), direction, &sites, times.clone())?, sites));
            }
            state.as_mut().map_or(Ok(0), |(builder, _)| builder.add(&file))
        };
        match add() {
            Ok(n) => strangers += n,
            Err(e) => failed.push((key.clone(), e)),
        }
    }
    drop(arriving);
    match state {
        Some((builder, sites)) if failed.len() < keys.len() => {
            let clamped = builder.clamped();
            Ok(Ingested { object: builder.finish()?, sites, failed, clamped, strangers, downloaded })
        }
        _ => Err(failed.into_iter().next().map_or(Error::Missing("files to ingest".to_owned()), |(_, e)| e)),
    }
}
