use serde::{Deserialize, Serialize};

use crate::error::ProviderError;

/// Open-Meteo runs several servers that update at slightly different moments. Wait this long
/// after a run appears before fetching it.
pub const SETTLE_SECS: i64 = 600;

/// From `/data/<model>/static/meta.json`. Forecast responses do not name their run, so this is the
/// only source for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunMeta {
    #[serde(rename = "last_run_initialisation_time")]
    pub run_at: i64,
    #[serde(rename = "last_run_availability_time")]
    pub available_at: i64,
    #[serde(rename = "update_interval_seconds")]
    pub update_every_secs: i64,
    // `data_end_time` is left out on purpose: for ECMWF it stops at day 6 although data runs to 15.
}

impl RunMeta {
    /// Worth spending quota on: newer than what we hold, and settled on all servers.
    pub fn should_fetch(&self, held_run: Option<i64>, now: i64) -> bool {
        held_run.is_none_or(|held| self.run_at > held) && now >= self.available_at.saturating_add(SETTLE_SECS)
    }
}

pub(crate) fn parse_meta(body: &[u8]) -> Result<RunMeta, ProviderError> {
    let meta: RunMeta = serde_json::from_slice(body).map_err(|e| crate::response::decode_error(&e))?;
    if meta.run_at <= 0 || meta.available_at < meta.run_at || meta.update_every_secs <= 0 {
        return Err(ProviderError::Decode("run times make no sense".to_owned()));
    }
    Ok(meta)
}
