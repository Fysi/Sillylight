//! Decisions: what to say about the numbers, and how sure to sound.
//!
//! Pure functions over `sl-core` types. No I/O, no clock and no words: results are [`sl_core::Say`] facts that a
//! locale turns into sentences. The rules and thresholds come from `docs/design.md`.

pub mod answers;
mod answers_driest;
mod answers_washing;
mod answers_windscreen;
pub mod forecast;
pub mod garden;
mod garden_light;
pub mod moments;
mod moments_count;
mod near_dangers;
mod near_days;
mod near_frost;
mod near_headline;
mod near_hours;
mod near_rain;
mod near_sun;
pub mod receipts;
pub mod sky;
mod sky_odds;
mod sky_sun;
pub mod voice;

use serde::{Deserialize, Serialize};
use sl_core::{Cell, LocalClock, UnixTime};

/// Where and when a question is asked.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub cell: Cell,
    pub now: UnixTime,
    pub clock: &'a dyn LocalClock,
}

/// How much weight an answer can bear. Shown beside it.
///
/// - `measured`: read from an instrument. Not used yet.
/// - `good_estimate`: worked out from a forecast that has everything it needs.
/// - `rule_of_thumb`: part of it is a guess of ours, or the forecast behind it is raw or lacks something.
/// - `experimental`: it leaves out things that matter, so do not count on it.
/// - `just_for_fun`: nothing to decide by. Not used yet.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    Measured,
    GoodEstimate,
    RuleOfThumb,
    Experimental,
    JustForFun,
}
