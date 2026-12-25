//! A patch through a day: where the sun falls, joined to the chance of cloud.

use crate::Scene;
use sl_core::{Between, Chance, NearForecast, Patch, Say, UnixTime};

/// One local day in one patch.
#[derive(Debug, Clone, PartialEq)]
pub struct GardenDay {
    /// Local midnight.
    pub from: UnixTime,
    /// Share of the patch in sun if the sky is clear, 0 to 100, one for every five minutes from `from`.
    pub lit_pct: Vec<u8>,
    /// Stretches when most of the patch is lit.
    pub windows: Vec<Between>,
    /// Hours with any sun on the patch, and the chance of the sky being clear enough to notice.
    pub hours: Vec<GardenHour>,
    pub best_seat: Option<Seat>,
    pub season: Season,
    pub lines: Vec<Say>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GardenHour {
    pub at: UnixTime,
    /// Minutes of this hour with most of the patch lit under a clear sky.
    pub lit_min: u8,
    /// `None` when there is no cloud forecast for the hour.
    pub clear: Option<Chance>,
}

/// The point that gets the most sun that day. Offsets are from the middle of the patch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seat {
    pub east_m: f32,
    pub north_m: f32,
    pub lit_min: u16,
    pub window: Between,
}

/// When direct sun leaves the patch for the winter and when it comes back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Season {
    /// Some sun every day of the year.
    AllYear,
    /// Dates are a range when nearby points disagree.
    Returns {
        earliest: UnixTime,
        latest: UnixTime,
    },
    Leaves {
        earliest: UnixTime,
        latest: UnixTime,
    },
    /// No direct sun all year.
    Never,
    /// The scan has too many gaps to say.
    Unknown,
}

/// `None` when the patch is not one we can read. `day` is any time on the local day asked about.
pub fn garden(
    _scene: Scene<'_>,
    _patch: &Patch,
    _day: UnixTime,
    _near: Option<&NearForecast>,
) -> Option<GardenDay> {
    None
}
