//! Downloads the files of one parameter into a [`Series`].

use crate::bucket;
use crate::catalog::SpotKey;
use crate::param::Spec;
use crate::series::Series;
use crate::site::SiteTable;
use crate::spot::SpotFile;
use crate::time::UnixTime;
use crate::{Error, Result};
use bytes::Bytes;
use futures_util::{StreamExt, stream};
use sl_core::ports::HttpClient;

/// Files on their way at the same time. The Workers platform allows six connections.
const PARALLEL: usize = 6;
/// Real files are 0.3 to 0.6 MB.
const MAX_FILE: usize = 4 << 20;

/// What became of the files.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Outcome {
    /// Files now in the series.
    pub added: usize,
    pub failed: usize,
    /// Why the first one failed.
    pub first_error: Option<Error>,
    pub downloaded: usize,
}

async fn download(http: &dyn HttpClient, spec: &Spec, (valid, base): (UnixTime, UnixTime)) -> Result<Bytes> {
    let path = SpotKey { product: spec.product, param: spec.param.to_owned(), valid, base }.path();
    let file = bucket::get(http, spec.product.bucket(), &path, MAX_FILE).await?;
    file.ok_or(Error::Missing("spot file"))
}

/// The sites that a file covers.
pub async fn sites(http: &dyn HttpClient, spec: &Spec, file: (UnixTime, UnixTime)) -> Result<SiteTable> {
    let bytes = download(http, spec, file).await?;
    SpotFile::parse(&bytes, &mut Vec::new())?.sites()
}

/// Fills hours of `series` from files given as valid and base time. An hour whose file fails keeps what it had.
///
/// Files are decoded as they arrive, so memory stays at the series plus a few files.
pub async fn fill(
    http: &dyn HttpClient,
    spec: &Spec,
    series: &mut Series,
    files: Vec<(UnixTime, UnixTime)>,
) -> Outcome {
    let mut arriving = stream::iter(files)
        .map(|file| async move { (file.0, download(http, spec, file).await) })
        .buffer_unordered(PARALLEL);
    let mut outcome = Outcome::default();
    let mut scratch = Vec::new();
    while let Some((valid, bytes)) = arriving.next().await {
        let add = || {
            let bytes = bytes?;
            outcome.downloaded += bytes.len();
            let file = SpotFile::parse(&bytes, &mut scratch)?;
            if file.valid != valid {
                return Err(Error::Corrupt { what: "valid time" });
            }
            series.add(spec, &file)
        };
        match add() {
            Ok(()) => outcome.added += 1,
            Err(error) => {
                outcome.failed += 1;
                outcome.first_error.get_or_insert(error);
            }
        }
    }
    outcome
}
