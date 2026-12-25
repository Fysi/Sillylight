//! Which voice the whole screen uses.

use crate::Scene;
use sl_core::{Mood, NearForecast, Warnings};

/// Picks the mood. `plain` is the user's own setting.
///
/// Hazard wins over everything: any title left in `warnings.active`, however old the check is, any hazard limit met,
/// or an input missing that is needed to rule a hazard out. Plain comes next: the user asked, or the warnings check is stale. With no warnings source
/// connected, jokes need every hazard number to be well below its limit.
pub fn mood(_scene: Scene<'_>, near: Option<&NearForecast>, _warnings: &Warnings, _plain: bool) -> Mood {
    // Nothing is known to be harmless until this is written.
    let _ = near;
    Mood::Hazard
}
