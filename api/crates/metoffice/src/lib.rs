//! Readers for the Met Office open-data buckets on AWS.
//!
//! * [`spot`] blended percentile and probability files, one per parameter and valid time, all sites.
//! * [`series`] the `[site][time][level]` object this project stores, and [`ingest`] that fills it.
//! * [`ensemble`] hourly rain from the MOGREPS-UK members, at chosen 2 km cells.
//! * [`landobs`] one-minute station readings, aggregated to clock hours.
//! * [`radar`] the 1 km rain-rate composite, read around one place or at many.
//!
//! Nothing here reads a clock or opens a socket: requests go through [`sl_core::ports::HttpClient`]. No error holds
//! a key, an address or a value from a file.

pub mod bucket;
pub mod catalog;
pub mod ensemble;
mod error;
pub mod grid;
pub mod hdf5;
pub mod ingest;
pub mod landobs;
pub mod param;
pub mod radar;
pub mod series;
pub mod site;
pub mod spot;
pub use error::Error;
pub use sl_core::time;

/// Shorthand for results in this crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;
