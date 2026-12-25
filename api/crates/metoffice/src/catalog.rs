//! Choosing files. The blended product is a rolling stream, so the rule is: for each parameter and
//! valid time, take the file with the newest base time. The Met Office gives the same advice.

use crate::http::{Fetch, Origin};
use crate::param::Product;
use crate::s3::{self, Query};
use crate::time::UnixTime;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Identifies one spot file.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SpotKey {
    /// Source product.
    pub product: Product,
    /// Parameter name as spelled in the key.
    pub param: String,
    /// Time the values are for. Accumulations and maxima cover the period ending here.
    pub valid: UnixTime,
    /// Blend time. Newer is better.
    pub base: UnixTime,
}

impl SpotKey {
    /// `uk-spot-percentiles/2026/12/25/T0930Z/20261227T1200Z-B20261225T0930Z-temperature_at_screen_level.nc`
    pub fn path(&self) -> String {
        format!(
            "{}{}-B{}-{}.nc",
            base_prefix(self.product, self.base),
            self.valid.stamp(),
            self.base.stamp(),
            self.param
        )
    }

    /// Reads a key back.
    pub fn parse(product: Product, path: &str) -> Result<Self> {
        let bad = || Error::parse("spot file key", path);
        let name = path.rsplit('/').next().and_then(|n| n.strip_suffix(".nc")).ok_or_else(bad)?;
        let (valid, rest) = name.split_once("-B").ok_or_else(bad)?;
        let (base, param) = rest.split_once('-').ok_or_else(bad)?;
        Ok(Self {
            product,
            param: param.to_owned(),
            valid: UnixTime::parse(valid)?,
            base: UnixTime::parse(base)?,
        })
    }
}

fn base_prefix(product: Product, base: UnixTime) -> String {
    let stamp = base.stamp();
    let time = stamp.split_once('T').map_or("", |(_, t)| t);
    format!("{}/{}/T{time}/", product.folder(), base.day_path())
}

/// Base times to look at, newest first. They come every 15 minutes.
pub fn base_times(now: UnixTime, hours: i64) -> impl Iterator<Item = UnixTime> {
    const STEP: i64 = 900;
    let newest = now.0.div_euclid(STEP);
    (0..=hours * 4).map(move |i| UnixTime((newest - i) * STEP))
}

/// Lists every file of one base time.
pub async fn list_base<F: Fetch>(
    fetch: &F,
    origin: &Origin,
    product: Product,
    base: UnixTime,
) -> Result<Vec<SpotKey>> {
    let prefix = base_prefix(product, base);
    let page = s3::list(fetch, origin, &Query { prefix: &prefix, ..Query::default() }, 10).await?;
    // Files with names we do not understand are skipped: new parameters must not break old ones.
    Ok(page.objects.iter().filter_map(|o| SpotKey::parse(product, &o.key).ok()).collect())
}

/// The newest file per parameter and valid time.
#[derive(Debug, Clone, Default)]
pub struct Newest(BTreeMap<(Product, String), BTreeMap<UnixTime, UnixTime>>);

impl Newest {
    /// Offers files; older bases never replace newer ones, whatever the order.
    pub fn extend(&mut self, keys: impl IntoIterator<Item = SpotKey>) {
        for k in keys {
            let base = self.0.entry((k.product, k.param)).or_default().entry(k.valid).or_insert(k.base);
            *base = (*base).max(k.base);
        }
    }

    /// Files for whole-hour valid times in `from..=to`, in time order.
    pub fn hourly(&self, product: Product, param: &str, from: UnixTime, to: UnixTime) -> Vec<SpotKey> {
        self.0
            .get(&(product, param.to_owned()))
            .into_iter()
            .flat_map(|times| times.range(from..=to))
            .filter(|(valid, _)| valid.hour_floor() == **valid)
            .map(|(valid, base)| SpotKey { product, param: param.to_owned(), valid: *valid, base: *base })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str =
        "uk-spot-percentiles/2026/12/25/T0800Z/20261229T0600Z-B20261225T0800Z-wind_gust_at_10m_max-PT01H.nc";

    #[test]
    fn keys_round_trip() {
        let k = SpotKey::parse(Product::Percentiles, KEY).unwrap();
        assert_eq!(k.param, "wind_gust_at_10m_max-PT01H");
        assert_eq!(k.path(), KEY);
        assert!(SpotKey::parse(Product::Percentiles, "index.html").is_err());
    }

    #[test]
    fn newest_base_wins_in_any_order() {
        let k = |base: &str| SpotKey {
            base: UnixTime::parse(base).unwrap(),
            ..SpotKey::parse(Product::Percentiles, KEY).unwrap()
        };
        let mut n = Newest::default();
        n.extend([k("20261225T0830Z"), k("20261225T0845Z"), k("20261225T0800Z")]);
        let t = UnixTime::parse("20261229T0600Z").unwrap();
        let got = n.hourly(Product::Percentiles, "wind_gust_at_10m_max-PT01H", t, t);
        assert_eq!(got, [k("20261225T0845Z")]);
        assert!(n.hourly(Product::Probabilities, "wind_gust_at_10m_max-PT01H", t, t).is_empty());
    }

    #[test]
    fn quarter_hour_times_are_left_out() {
        let mut k = SpotKey::parse(Product::Percentiles, KEY).unwrap();
        k.valid = k.valid.plus(900);
        let mut n = Newest::default();
        n.extend([k.clone()]);
        assert!(n.hourly(Product::Percentiles, &k.param, UnixTime(0), UnixTime(i64::MAX)).is_empty());
    }

    #[test]
    fn base_times_step_back_a_quarter_hour() {
        let now = UnixTime::parse("20261225T0953Z").unwrap();
        let got: Vec<_> = base_times(now, 1).map(UnixTime::stamp).collect();
        assert_eq!(
            got,
            ["20261225T0945Z", "20261225T0930Z", "20261225T0915Z", "20261225T0900Z", "20261225T0845Z"]
        );
    }
}
