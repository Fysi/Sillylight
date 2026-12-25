//! Your Patch: what the sky and sun look like from one exact spot, in any country.
//!
//! Everything here is a pure function of its inputs. Bytes arrive through
//! [`source::RangeSource`]; times arrive as Unix seconds. Nothing reads a clock,
//! opens a socket or panics on bad data.

pub mod codec;
pub mod error;
pub mod far;
pub mod hillshade;
pub mod horizon;
pub mod raster;
pub mod skyline;
pub mod solar;
pub mod source;
pub mod sunlight;
pub mod tiff;
pub mod zip_stream;

pub use error::PatchError;
