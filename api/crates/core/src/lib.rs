//! Shared types, and the traits that the platform, the regions and the locales implement.
//!
//! No I/O and no clock. Money, laws and privacy show up as types here: [`ExactPin`] cannot be logged,
//! [`LicenceClass`] says what may be mixed, and [`RainEvent`] stops unlike chances being compared.

pub mod chance;
pub mod error;
pub mod geo;
pub mod jobs;
pub mod outlook;
pub mod ports;
pub mod region;
pub mod say;
pub mod scan;
pub mod source;
pub mod time;
pub mod weather;

pub use chance::{Chance, Probability, RainEvent, RainOdds};
pub use error::{Error, Fault, Result};
pub use geo::{Bounds, Cell, ExactPin, LatLon, distance_km};
pub use jobs::Job;
pub use outlook::OutlookSource;
pub use ports::Ports;
pub use region::Region;
pub use say::{Line, LocalClock, Mood, Phrasebook, Say};
pub use scan::{Patch, PatchMaker, Preview, Scan};
pub use source::{LicenceClass, Source};
pub use time::UnixTime;
pub use weather::*;
