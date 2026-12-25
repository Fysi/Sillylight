//! The first days: one sentence, how sure, and what stands beside it.

use crate::Scene;
use sl_core::{Chance, NearForecast, Outlook, Receipts, Say, UnixTime};

/// What leads the forecast screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Brief {
    pub headline: Say,
    /// The chance behind the headline, when it has one.
    pub chance: Option<Chance>,
    /// Shown under it, most useful first: the track record for calls like this, what is missing, how old it is.
    pub beside: Vec<Say>,
    pub days: Vec<Day>,
}

/// One local calendar day. A number is there only if the source covers the whole day or publishes it as such.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    /// Local date, `2026-12-25`.
    pub date: String,
    pub from: UnixTime,
    pub to: UnixTime,
    pub low_c: Option<i16>,
    pub high_c: Option<i16>,
    /// From the source's own long windows, never worked out from hourly chances.
    pub rain: Option<Chance>,
    /// `None` when the sun does not rise or set that day.
    pub sunrise: Option<UnixTime>,
    pub sunset: Option<UnixTime>,
}

pub fn brief(_scene: Scene<'_>, _near: &NearForecast, _receipts: Option<&Receipts>) -> Brief {
    Brief { headline: Say::NoForecast, chance: None, beside: Vec::new(), days: Vec::new() }
}

/// Says so when the global models see a different day from the region's own forecast. The two chances must be for
/// the same rain event and the same hours. They sit side by side and are never averaged.
pub fn second_opinion(_scene: Scene<'_>, _near: &NearForecast, _outlook: &Outlook) -> Option<Say> {
    None
}
