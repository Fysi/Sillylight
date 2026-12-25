//! Marking our own homework.

use crate::Scene;
use sl_core::{Check, Receipts, Say};

/// The Receipts screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Marks {
    /// The score, then the worst recent miss, in the order to show them.
    pub lines: Vec<Say>,
    /// The last fortnight at this place, newest first.
    pub fortnight: Vec<Check>,
    /// How chances turned out across the whole region, live and replayed kept apart.
    pub region: Vec<Reliability>,
}

/// "When we said about 70%, it rained 68 times in 100."
#[derive(Debug, Clone, PartialEq)]
pub struct Reliability {
    pub replayed: bool,
    /// Independent days behind it. Below 30, clients show counts and no percentages.
    pub days: u32,
    pub bins: Vec<Bin>,
    /// Share of the error removed compared with always saying the average, 0 to 1. `None` below 30 days.
    pub skill: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bin {
    /// Average of what we said, 0 to 1.
    pub said: f64,
    pub happened: u32,
    pub of: u32,
}

pub fn marks(_scene: Scene<'_>, _receipts: &Receipts) -> Marks {
    Marks::default()
}
