//! Dates people plan around: bank holidays, and a few that everyone knows.

use sl_core::{
    Cell, UnixTime,
    region::{Credited, SpecialDay},
};

/// Bank holidays differ between the four nations, so it depends on the place.
pub fn special_days(_cell: Cell, _after: UnixTime) -> Credited<SpecialDay> {
    Credited::default()
}
