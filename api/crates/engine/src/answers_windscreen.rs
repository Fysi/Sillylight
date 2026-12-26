//! Whether the windscreen will need scraping in the morning. About the glass only: it never says a road is clear.

use crate::{
    Label, Scene,
    answers::{Answer, AnswerKind, Inputs},
    near_frost::{Air, GLASS, chance_below_zero},
    near_hours::{Slot, ahead},
    near_rain::{Rain, shown},
};
use sl_core::{Chance, Input, Patch, Probability, Say};
use std::{collections::BTreeSet, ops::Range};

/// When people drive off. Local hours, our judgement.
const MORNING: Range<i64> = 5..10;
/// A windscreen leans back, so it sees less sky than flat ground. Our estimate.
const LEAN: f64 = 0.8;
/// Rain this recent is still on the glass. Our judgement.
const WET_FOR_H: usize = 3;
const LIKELY_PCT: u8 = 50;
/// Above this nobody asks. A clear sky cools glass by some 5 °C, so the chance is below 5%. That is the lowest we say,
/// and it would read as a 1 in 20 chance of ice in a heatwave.
const TOO_WARM_C: f64 = 8.0;

pub fn windscreen(scene: Scene<'_>, inputs: Inputs<'_>) -> Answer {
    let slots = ahead(scene, inputs.near);
    let rain = Rain::new(inputs.near, &slots);
    let morning = next_morning(scene, &slots);
    // How fast glass cools is a guess until people have told us about their windscreens.
    let (kind, label) = (AnswerKind::Windscreen, Label::RuleOfThumb);
    if slots.iter().take(morning.end).all(is_too_warm) {
        return Answer { kind, label, say: None, window: None, missing: Vec::new(), used_patch: false };
    }
    let worst = |sky_view| {
        let chances =
            morning.clone().filter_map(|hour| Some(icy_glass(&slots, &rain, hour, sky_view).ok()?.0));
        chances.reduce(f64::max).and_then(Probability::clamped).map(Chance::from)
    };
    let open = worst(LEAN);
    let own = inputs.patch.and_then(open_sky).and_then(|sky_view| worst(LEAN * sky_view)).or(open);
    let missing: BTreeSet<Input> = morning.clone().filter_map(|hour| lacks(&slots, &rain, hour)).collect();
    let starts = slots.get(morning.start).map(|slot| slot.at);
    let say = own.zip(starts).map(|(chance, morning)| match chance.percent() {
        LIKELY_PCT.. => Say::WindscreenIcy { morning, chance },
        _ => Say::WindscreenMaybe { morning, chance },
    });
    Answer {
        kind,
        label,
        window: say.is_some().then(|| rain.between(&morning)),
        say,
        missing: missing.into_iter().collect(),
        used_patch: own != open,
    }
}

/// Even if it gets as cold as the forecast's 10th percentile.
fn is_too_warm(slot: &Slot<'_>) -> bool {
    slot.read(|h| h.temp_c.map(|s| s.p10), Input::Temperature).is_ok_and(|cold| cold > TOO_WARM_C)
}

/// The hours of this morning that are left, or tomorrow's.
fn next_morning(scene: Scene<'_>, slots: &[Slot<'_>]) -> Range<usize> {
    let is_morning = |slot: &Slot<'_>| MORNING.contains(&scene.clock.local(slot.at).hour);
    let Some(first) = slots.iter().position(is_morning) else { return 0..0 };
    let length = slots.iter().skip(first).take_while(|slot| is_morning(slot)).count();
    first..first + length
}

/// Chance of ice on the glass at the start of an hour: frost from the air, or rain that was there and froze. With
/// it, whether the number rests on rain that nobody could tell us about, which counts as fallen.
fn icy_glass(slots: &[Slot<'_>], rain: &Rain, hour: usize, sky_view: f64) -> Result<(f64, bool), Input> {
    let slot = slots.get(hour).ok_or(Input::Temperature)?;
    let air = Air::of(slot)?;
    let glass = if slot.no_sun { air.surface_c(GLASS, sky_view) } else { air.temp_c };
    let (frost, wet) = (air.chance_of_frost(glass), was_wet(rain, hour));
    // Both have to be true, so it is at most as likely as the less likely one.
    let frozen_rain = chance_below_zero(glass).min(wet.unwrap_or(1.0));
    let percent = |chance| Probability::clamped(chance).map(shown);
    Ok((frost.max(frozen_rain), wet.is_none() && percent(frozen_rain) > percent(frost)))
}

/// Chance that rain fell just before. `None` when nobody said, or it is before the forecast starts.
fn was_wet(rain: &Rain, hour: usize) -> Option<f64> {
    let before = hour.saturating_sub(WET_FOR_H)..hour;
    if before.is_empty() { None } else { rain.at_most(&before).map(|odds| odds.chance.get()) }
}

fn lacks(slots: &[Slot<'_>], rain: &Rain, hour: usize) -> Option<Input> {
    match icy_glass(slots, rain, hour, LEAN) {
        Ok((_, is_rain_unknown)) => is_rain_unknown.then_some(Input::Rain),
        Err(input) => Some(input),
    }
}

/// How open the sky is around the pin, on average, because a car stands somewhere near it.
fn open_sky(patch: &Patch) -> Option<f64> {
    let views = || patch.points.iter().map(|point| f64::from(point.sky_view)).filter(|v| v.is_finite());
    let count = u32::try_from(views().count()).ok().filter(|n| *n > 0)?;
    Some((views().sum::<f64>() / f64::from(count)).clamp(0.0, 1.0))
}
