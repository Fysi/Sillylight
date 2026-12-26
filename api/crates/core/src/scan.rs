//! Your Patch: what a laser scan says about one spot.
//!
//! The server works these out, returns them and forgets them. A skyline can be matched against public scans
//! to find the house, so treat a [`Patch`] like the address itself.

use crate::{ExactPin, Ports, Result, Source, UnixTime};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::fmt;

/// The answer to a request that may need a scan we have not fetched yet.
#[derive(Debug, Clone, PartialEq)]
pub enum Scan<T> {
    Ready(T),
    /// Being fetched. Ask again; nothing about the pin was kept.
    Preparing {
        retry_after_secs: u32,
    },
    /// Nobody has flown a scan here, or we may not use it.
    NotCovered,
    /// The scan's publisher is not answering.
    Busy {
        retry_after_secs: u32,
    },
}

impl<T> Scan<T> {
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Scan<U> {
        match self {
            Self::Ready(t) => Scan::Ready(f(t)),
            Self::Preparing { retry_after_secs } => Scan::Preparing { retry_after_secs },
            Self::NotCovered => Scan::NotCovered,
            Self::Busy { retry_after_secs } => Scan::Busy { retry_after_secs },
        }
    }
}

/// The scan under the pin, and how old it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Survey {
    pub id: String,
    pub name: String,
    /// As its publisher puts it: `2016 to 2022`.
    pub flown: String,
    pub cell_m: f32,
}

/// Heights around a pin, so that a phone can draw moving shade.
#[derive(Clone, PartialEq)]
pub struct Preview {
    pub survey: Survey,
    /// Everything that went into it, the survey under the pin first.
    pub sources: Vec<Source>,
    pub width: u16,
    pub height: u16,
    pub cell_m: f32,
    /// Row by row from the north-west corner: centimetres above `base_m`. [`Preview::NO_DATA`] is a gap.
    pub heights_cm: Vec<u16>,
    /// Ground height without buildings and trees, on the same scale.
    pub ground_cm: Vec<u16>,
    pub base_m: f32,
    /// Where the pin landed, in cells from the north-west corner.
    pub pin_col: f32,
    pub pin_row: f32,
    /// `lat = a + b*col + c*row`, then the same three for `lon`.
    pub to_lat_lon: [f64; 6],
    /// Angle from true north to the top of the grid, degrees clockwise.
    pub grid_north_deg: f32,
    /// The same view as a shaded picture, for clients that do not draw their own.
    pub relief_png: Vec<u8>,
}

impl Preview {
    pub const NO_DATA: u16 = u16::MAX;
}

/// Where the pin is.
///
/// - `ground`: on the ground, also when a roof or a tree is above it. This is the default.
/// - `roof`: on top of whatever the scan saw there, such as a roof terrace.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StandingOn {
    Ground,
    Roof,
}

/// The sky as seen from an area about 5 m across. Like [`Preview`], it cannot be printed or serialised, so that
/// it does not end up in a log or a cache.
#[derive(Clone, PartialEq)]
pub struct Patch {
    /// Raised when the meaning of a field changes. An older one is refused, and the phone makes a new patch.
    pub version: u16,
    pub made_at: UnixTime,
    pub survey: Survey,
    /// Everything that went into it, the survey under the pin first. Hills usually come from another source.
    pub sources: Vec<Source>,
    pub standing_on: StandingOn,
    /// Set when something is overhead at ground level: a roof, a tree or a parked van.
    pub covered_by_m: Option<f32>,
    /// Share of the surroundings the scan really covered, 0 to 1. Gaps count as open sky, so low is bad.
    pub coverage: f32,
    /// The middle first, then rings around it.
    pub points: Vec<PatchPoint>,
}

impl Patch {
    pub const VERSION: u16 = 1;
    /// Directions in a skyline, half a degree apart, clockwise from true north.
    pub const BEARINGS: usize = 720;
    /// More than any patch we make, so a hostile one is refused before any work.
    pub const MAX_POINTS: usize = 32;
}

#[derive(Clone, PartialEq)]
pub struct PatchPoint {
    /// Metres from the middle.
    pub east_m: f32,
    pub north_m: f32,
    /// Share of the sky that is open, 0 to 1, weighted for heat loss.
    pub sky_view: f32,
    /// Skyline height in hundredths of a degree for each bearing.
    pub skyline_cdeg: Vec<u16>,
}

macro_rules! hidden {
    ($($name:ident),+) => {$(
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(concat!(stringify!($name), "(hidden)"))
            }
        }
    )+};
}

// Each of them gives away the pin.
hidden!(Preview, Patch, PatchPoint);

/// What a region does to turn a pin into a scan.
#[async_trait]
pub trait PatchMaker: Send + Sync {
    /// Whether the scans around the pin are here and ready. Queues the fetch when they are not. Cheap enough to
    /// ask again and again: the day's allowance is spent only on what comes after a `Ready`.
    async fn check(&self, ports: &Ports, pin: &ExactPin) -> Result<Scan<()>>;
    /// The view people place their pin on.
    async fn preview(&self, ports: &Ports, pin: &ExactPin) -> Result<Scan<Preview>>;
    async fn build(&self, ports: &Ports, pin: &ExactPin, standing_on: StandingOn) -> Result<Scan<Patch>>;
}
