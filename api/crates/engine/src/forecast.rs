//! The first days: one sentence, how sure, and what stands beside it.

use crate::Scene;
use sl_core::{Chance, Mood, NearForecast, Outlook, Receipts, Say, UnixTime, Warnings, time::DAY};

/// What leads the forecast screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Brief {
    /// Never one that [`Say::reassures`] when the mood is `Hazard`: it would not be said, and the forecast would
    /// have no first line on the day it matters most. A dry day under a warning leads with
    /// [`Say::WarningInForce`].
    pub headline: Say,
    /// The chance behind the headline, when it has one.
    pub chance: Option<Chance>,
    /// How calls like this one turned out. Only from enough days.
    pub track_record: Option<Say>,
    /// Shown under it, most useful first: what is missing, how old it is, that nobody could check for warnings.
    pub beside: Vec<Say>,
    pub days: Vec<Day>,
    /// When these words stop being true: the end of what the headline is about, the next local midnight or the
    /// moment the warnings check gets too old, whichever comes first.
    pub valid_until: UnixTime,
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

/// `mood` is what [`crate::voice::mood`] said for the same inputs.
pub fn brief(
    scene: Scene<'_>,
    _near: &NearForecast,
    _warnings: &Warnings,
    _mood: Mood,
    _receipts: Option<&Receipts>,
) -> Brief {
    Brief {
        headline: Say::NoForecast,
        chance: None,
        track_record: None,
        beside: Vec::new(),
        days: Vec::new(),
        valid_until: scene.clock.midnight(scene.now.plus(DAY)),
    }
}

/// Says so when the global models see a different day from the region's own forecast. The two chances must be for
/// the same rain event and the same hours. They sit side by side and are never averaged. Silent when either is
/// old, since then they differ for the wrong reason.
pub fn second_opinion(_scene: Scene<'_>, _near: &NearForecast, _outlook: &Outlook) -> Option<Say> {
    None
}
