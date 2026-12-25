//! The whole provider against a made-up Open-Meteo that answers with recorded data.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod fake;
mod limits;
mod near;
mod outlook;
mod versions;
mod weathernext;
