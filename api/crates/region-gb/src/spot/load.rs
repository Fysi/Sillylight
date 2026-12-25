//! Puts the files of one parameter into its stored object.

use super::{list::Reach, store, upstream};
use sl_core::{Fault, Ports, Result, UnixTime};
use sl_metoffice::{ingest, param::Spec, series::Series, site::SiteTable};

/// Downloads the files that are newer than what is stored. An hour whose file fails keeps its older values, and the
/// job then fails so that it runs again, for the files that are still missing.
pub async fn load(
    ports: &Ports,
    spec: &'static Spec,
    reach: Reach,
    mut files: Vec<(UnixTime, UnixTime)>,
    now: UnixTime,
) -> Result<()> {
    // The job may have waited for hours.
    let first = spec.valid_times(now.hour_floor()).next().unwrap_or(now);
    files.retain(|(valid, _)| *valid >= first);

    let mut old = store::current(ports, spec).await?.filter(|s| s.follows(spec));
    if let Some(series) = &mut old {
        series.move_on(first, now);
    }
    let had = old.as_ref().map_or(0, hours);
    let mut series = match old {
        Some(series) if reach == Reach::Near => series,
        old => renew(ports, spec, old, &files, first, now).await?,
    };

    files.retain(|(valid, base)| series.header().blend(*valid).is_none_or(|stored| stored < *base));
    if files.is_empty() {
        return Ok(());
    }
    let outcome = ingest::fill(&*ports.http, spec, &mut series, files).await;
    let number = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
    ports.telemetry.event(
        "gb.spot.load",
        &[
            ("hours", number(outcome.added)),
            ("failed", number(outcome.failed)),
            ("bytes", number(outcome.downloaded)),
        ],
    );
    // Merging never loses an hour. Starting again with a new list of sites can.
    if hours(&series) < had {
        return Err(upstream(Fault::Incomplete("fewer hours than are stored")));
    }
    if outcome.added > 0 {
        store::replace(ports, spec, series, now).await?;
    }
    outcome.first_error.map_or(Ok(()), |error| Err(upstream(error)))
}

fn hours(series: &Series) -> usize {
    series.header().blends.iter().flatten().count()
}

/// The stored series, or an empty one when the Met Office has changed its list of sites or nothing is stored.
async fn renew(
    ports: &Ports,
    spec: &'static Spec,
    old: Option<Series>,
    files: &[(UnixTime, UnixTime)],
    first: UnixTime,
    now: UnixTime,
) -> Result<Series> {
    let sites = site_list(ports, spec, files).await?;
    // Every time, so that a lost list comes back.
    store::keep_sites(ports, &sites).await?;
    Ok(match old {
        Some(series) if series.header().site_table == sites.fingerprint() => series,
        _ => Series::empty(spec, &sites, first, spec.hours(), now),
    })
}

/// From the first file that can be read. After three failures the bucket is probably down.
async fn site_list(ports: &Ports, spec: &'static Spec, files: &[(UnixTime, UnixTime)]) -> Result<SiteTable> {
    let mut last = upstream(Fault::Incomplete("no files"));
    for file in files.iter().take(3) {
        match ingest::sites(&*ports.http, spec, *file).await {
            Ok(sites) => return Ok(sites),
            Err(error) => last = upstream(error),
        }
    }
    Err(last)
}
