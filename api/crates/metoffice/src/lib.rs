//! Readers for the Met Office open-data buckets on AWS.
//!
//! * [`spot`] blended percentile and probability files, one per parameter and valid time, all sites.
//! * [`ensemble`] MOGREPS-UK member fields, read at one 2 km cell and its neighbourhood.
//! * [`landobs`] one-minute station readings, aggregated to clock hours.
//! * [`radar`] the 1 km rain-rate composite, read at a point.
//! * [`series`] the `[site][time][level]` object this project stores in R2.
//!
//! Nothing here reads a clock, opens a socket or uses `unsafe`. HTTP goes through [`http::Fetch`].

pub mod catalog;
pub mod ensemble;
mod error;
pub mod grid;
pub mod hdf5;
pub mod http;
pub mod ingest;
pub mod landobs;
pub mod param;
pub mod radar;
pub mod s3;
pub mod series;
pub mod site;
pub mod spot;
pub use error::Error;
pub use sl_core::time;

/// Shorthand for results in this crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;
