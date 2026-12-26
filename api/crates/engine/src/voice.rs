//! Which voice the whole screen uses.

use crate::{Scene, near_dangers::dangers};
use sl_core::{Mood, NearForecast, UnixTime, WarningStatus, Warnings, time::MINUTE};

/// How long a look at the official warnings may be relied on. Developers who use the National Severe Weather Warning
/// Service report that its licence allows 10 minutes of delay at most. We have not read the licence ourselves.
const WARNINGS_FRESH_S: i64 = 10 * MINUTE;

/// Picks the mood. `plain` is the user's own setting.
///
/// Hazard wins over everything: any title left in `warnings.active`, however old the check is, any hazard limit
/// met, or an input missing that is needed to rule a hazard out. Plain comes next: the user asked, or the warnings
/// check is stale. With no warnings source connected, jokes need the next 12 hours to be well short of every limit.
pub fn mood(scene: Scene<'_>, near: Option<&NearForecast>, warnings: &Warnings, plain: bool) -> Mood {
    let Some(near) = near else { return Mood::Hazard };
    let found = dangers(scene, near);
    if warning_in_force(warnings) || !found.met.is_empty() || !found.unknown.is_empty() {
        return Mood::Hazard;
    }
    let may_joke = match warnings.status {
        WarningStatus::NotConfigured => found.calm,
        _ => relied_on_until(warnings, scene.now).is_some(),
    };
    if plain || !may_joke { Mood::Plain } else { Mood::Witty }
}

/// Whether the way to the official warnings goes above our own words: one is in force, something severe is coming, or
/// too much is missing to rule that out. Narrower than [`Mood::Hazard`], which a one in ten chance of a breezy
/// afternoon is enough for. A screen that cries wolf is not read on the day it matters.
pub fn official_first(scene: Scene<'_>, near: Option<&NearForecast>, warnings: &Warnings) -> bool {
    warning_in_force(warnings) || near.is_none_or(|near| dangers(scene, near).severe)
}

pub(crate) fn warning_in_force(warnings: &Warnings) -> bool {
    warnings.status == WarningStatus::Active || !warnings.active.is_empty()
}

/// When a good warnings check gets too old. `None` when there is none to rely on now.
pub(crate) fn relied_on_until(warnings: &Warnings, now: UnixTime) -> Option<UnixTime> {
    let was_read = matches!(warnings.status, WarningStatus::Clear | WarningStatus::Active);
    let until = warnings.checked_at.filter(|_| was_read)?.plus(WARNINGS_FRESH_S);
    (until > now).then_some(until)
}
