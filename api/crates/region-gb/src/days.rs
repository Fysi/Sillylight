//! Dates people plan around: bank holidays, and a few that everyone knows.

use sl_core::{UnixTime, region::SpecialDay};

pub fn special_days(_after: UnixTime) -> Vec<SpecialDay> {
    Vec::new()
}
