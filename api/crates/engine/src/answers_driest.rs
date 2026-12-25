//! The best hour to go out in the rest of the waking day.

use crate::{
    Label, Scene,
    answers::{Answer, AnswerKind, Inputs},
    near_hours::ahead,
    near_rain::Rain,
};
use sl_core::{Chance, Input, Say};

/// Waking hours to choose from.
const CHOICE_H: usize = 12;
/// Wetter than this is no good hour, only the least bad one. In percent as shown, our judgement.
const TOO_WET: u8 = 40;

pub fn driest_hour(scene: Scene<'_>, inputs: Inputs<'_>) -> Answer {
    let slots = ahead(scene, inputs.near);
    let rain = Rain::new(inputs.near, &slots);
    // Whole hours only: what is left of this one is not worth planning for.
    let to_come = slots.iter().enumerate().filter(|(_, slot)| slot.awake && slot.at >= scene.now);
    let hours: Vec<usize> = to_come.map(|(hour, _)| hour).take(CHOICE_H).collect();
    // Compared as shown: an hour that is better by less than a step of 5% is no reason to wait.
    let known = hours.iter().filter_map(|hour| Some((*hour, Chance::from(rain.in_hour(*hour)?))));
    let best = known.reduce(|a, b| if b.1 < a.1 { b } else { a });
    let best = best.map(|(hour, chance)| (rain.between(&(hour..hour + 1)), chance));
    let say = best.map(|(window, chance)| match chance.percent() {
        ..=TOO_WET => Say::DriestHour { window, chance },
        _ => Say::NoDryHour { least_bad: window, chance },
    });
    let is_partial = hours.iter().any(|hour| rain.in_hour(*hour).is_none());
    Answer {
        kind: AnswerKind::DriestHour,
        label: if inputs.near.calibrated { Label::GoodEstimate } else { Label::RuleOfThumb },
        say,
        window: best.map(|(window, _)| window),
        missing: is_partial.then_some(Input::Rain).into_iter().collect(),
        used_patch: false,
    }
}
