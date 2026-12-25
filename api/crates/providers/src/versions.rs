//! Every member of the open ensembles, as its own version of a stretch of time.

use crate::{
    credits::credits,
    dataset::{Dataset, SIX_HOURS},
    model::Model,
    table::{Table, six_floor},
};
use sl_core::{
    Between, LicenceClass, UnixTime, Versions,
    time::{DAY, HOUR},
};

/// Beyond this no run can say anything, so there is nothing to fetch either.
pub(crate) const REACH_SECS: i64 = 15 * DAY;

/// `None` unless the table holds all of `window` that is still to come.
pub(crate) fn compose(rain: &Table, window: Between, now: UnixTime) -> Option<Versions> {
    // Rain at a time fell in the six hours before it. Only what is already over may be missing at the front.
    let earliest = rain.first().plus(-SIX_HOURS);
    if window.from >= window.to || window.from.max(now) < earliest {
        return None;
    }
    let from = six_floor(window.from.max(earliest));
    let covers = Between::new(from, six_floor(window.to.plus(SIX_HOURS - 1)));
    let step_ends = (1..=covers.seconds() / SIX_HOURS).map(|n| from.plus(n * SIX_HOURS));

    let mut used = Vec::new();
    let mut members: Vec<Vec<Option<f32>>> = Vec::new();
    for model in rain.models().filter(|m| m.licence() == LicenceClass::Open) {
        // The others still count when one system stops short of the window.
        if let Some(of_model) = versions_of(rain, model, step_ends.clone()) {
            members.extend(of_model);
            used.push(model);
        }
    }
    Some(Versions {
        covers,
        issued_at: used.iter().filter_map(|model| rain.run_of(*model)).min()?,
        step_h: u8::try_from(Dataset::Rain.step_secs() / HOUR).ok()?,
        members,
        sources: credits(used),
    })
}

/// One row per member, with its rain in each step. `None` when no member says anything about one of the steps.
fn versions_of(
    rain: &Table,
    model: Model,
    step_ends: impl Iterator<Item = UnixTime>,
) -> Option<Vec<Vec<Option<f32>>>> {
    let mut rows = vec![Vec::new(); usize::from(model.members())];
    for end in step_ends {
        let step = rain.member_rain(model, end);
        if step.iter().all(Option::is_none) {
            return None;
        }
        for (n, row) in rows.iter_mut().enumerate() {
            row.push(step.get(n).copied().flatten());
        }
    }
    Some(rows)
}
