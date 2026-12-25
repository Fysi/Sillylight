//! Choosing files. The blended product is a rolling stream, so the rule is: for each parameter and
//! valid time, take the file with the newest base time. The Met Office gives the same advice.

use crate::bucket::{self, Query};
use crate::param::Product;
use crate::time::UnixTime;
use crate::{Error, Result};
use sl_core::ports::HttpClient;
use std::collections::BTreeMap;

/// Identifies one spot file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotKey {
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
        const BAD: Error = Error::Corrupt { what: "spot file key" };
        let name = path.rsplit('/').next().and_then(|n| n.strip_suffix(".nc")).ok_or(BAD)?;
        let (valid, rest) = name.split_once("-B").ok_or(BAD)?;
        let (base, param) = rest.split_once('-').ok_or(BAD)?;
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

/// Every file of one base time, with when it was published.
///
/// Files with names we do not understand are left out: new parameters must not break old ones.
pub async fn list_base(
    http: &dyn HttpClient,
    product: Product,
    base: UnixTime,
) -> Result<Vec<(SpotKey, UnixTime)>> {
    /// The busiest base time needs 5.
    const MAX_PAGES: usize = 10;
    let prefix = base_prefix(product, base);
    let query = Query { prefix: &prefix, ..Query::default() };
    let page = bucket::list(http, product.bucket(), &query, MAX_PAGES).await?;
    let key = |o: bucket::Object| Some((SpotKey::parse(product, &o.key).ok()?, o.published));
    Ok(page.objects.into_iter().filter_map(key).collect())
}

/// The newest base time per parameter and valid time. A name alone would be ambiguous: hourly rain is in both
/// products.
#[derive(Debug, Clone, Default)]
pub struct Newest(BTreeMap<(Product, String), BTreeMap<UnixTime, UnixTime>>);

impl Newest {
    /// Offers a file. Older bases never replace newer ones, whatever the order.
    pub fn offer(&mut self, key: SpotKey) {
        let base = self.0.entry((key.product, key.param)).or_default().entry(key.valid).or_insert(key.base);
        *base = (*base).max(key.base);
    }

    /// Valid and base time of the files there are for `wanted`, in that order.
    pub fn files(
        &self,
        product: Product,
        param: &str,
        wanted: impl Iterator<Item = UnixTime>,
    ) -> Vec<(UnixTime, UnixTime)> {
        let known = self.0.get(&(product, param.to_owned()));
        wanted.filter_map(|valid| Some((valid, *known?.get(&valid)?))).collect()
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
        let t = |text| UnixTime::parse(text).unwrap();
        let mut newest = Newest::default();
        for base in ["20261225T0830Z", "20261225T0845Z", "20261225T0800Z"] {
            let key = SpotKey::parse(Product::Percentiles, KEY).unwrap();
            newest.offer(SpotKey { base: t(base), ..key });
        }
        let valid = t("20261229T0600Z");
        let files = |product, param| newest.files(product, param, [valid, valid.plus(3600)].into_iter());
        assert_eq!(files(Product::Percentiles, "wind_gust_at_10m_max-PT01H"), [(valid, t("20261225T0845Z"))]);
        assert!(files(Product::Probabilities, "wind_gust_at_10m_max-PT01H").is_empty());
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
