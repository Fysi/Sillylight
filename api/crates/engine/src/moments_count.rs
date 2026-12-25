//! Counting how many versions of a day stay dry.

use crate::moments::SkyStep;
use sl_core::{Between, RainEvent, UnixTime, Versions, time::HOUR};

/// Hourly rain from which a step is drawn as wet, and as a washout: the Met Office's limits between slight, moderate
/// and heavy rain, 0.5 and 4 mm/h (Fact Sheet 3, "Water in the atmosphere").
const WET_MM: f64 = 0.5;
const WASHOUT_MM: f64 = 4.0;

pub struct Count {
    /// Grim to glorious.
    pub skies: Vec<Vec<SkyStep>>,
    pub covers: Between,
    pub dry: u32,
}

impl Count {
    pub fn of(&self) -> u32 {
        u32::try_from(self.skies.len()).unwrap_or(u32::MAX)
    }
}

/// Counts over the steps that touch `window`. `None` when they do not cover all of it, or when no version is whole.
///
/// A version with a hole in it is left out, even if the rest of it is wet: leaving out only those that look dry
/// would tilt the count.
pub fn count(versions: &Versions, window: Between) -> Option<Count> {
    let step_secs = i64::from(versions.step_h) * HOUR;
    let start = versions.covers.from;
    if step_secs == 0 || window.to <= window.from {
        return None;
    }
    // Negative, and so not a place in a row, when the window starts first.
    let first = usize::try_from(window.from.since(start).div_euclid(step_secs)).ok()?;
    // The step that holds the last second of the window, and one more because ranges leave out their end.
    let end = usize::try_from((window.to.since(start) - 1) / step_secs + 1).ok()?;
    let whole = |member: &Vec<Option<f32>>| -> Option<Vec<f32>> {
        member.get(first..end)?.iter().map(|mm| mm.filter(|mm| mm.is_finite())).collect()
    };
    let mut rows: Vec<Vec<f32>> = versions.members.iter().filter_map(whole).collect();
    if rows.is_empty() {
        return None;
    }
    let limits = Limits::of(versions.step_h);
    // Rain that is drawn first, so that every dry version ends up after every wet one.
    let grimness = |row: &Vec<f32>| {
        let drawn: f32 = row.iter().filter(|mm| limits.classify(**mm) != SkyStep::Dry).sum();
        (drawn, row.iter().sum::<f32>())
    };
    rows.sort_by(|a, b| {
        let (a, b) = (grimness(a), grimness(b));
        b.0.total_cmp(&a.0).then(b.1.total_cmp(&a.1))
    });
    let skies: Vec<Vec<SkyStep>> =
        rows.iter().map(|row| row.iter().map(|mm| limits.classify(*mm)).collect()).collect();
    let dry = skies.iter().filter(|sky| sky.iter().all(|step| *step == SkyStep::Dry)).count();
    let at = |step: usize| -> Option<UnixTime> { Some(start.plus(i64::try_from(step).ok()? * step_secs)) };
    Some(Count { covers: Between::new(at(first)?, at(end)?), dry: u32::try_from(dry).ok()?, skies })
}

/// Millimetres in one step from which it is damp, wet and a washout.
struct Limits {
    damp: f32,
    wet: f32,
    washout: f32,
}

impl Limits {
    /// Rain seldom fills a long step, so its total grows with about the square root of its length. That turns
    /// [`RainEvent::HOURLY`], 0.2 mm, into the 0.5 mm of [`RainEvent::SIX_HOURS`]. Rounded to the 0.1 mm that
    /// sources give. The square root is our judgement.
    fn of(step_h: u8) -> Self {
        let in_step = |hourly_mm: f64| ((hourly_mm * f64::from(step_h).sqrt() * 10.0).round() / 10.0) as f32;
        Self { damp: in_step(RainEvent::HOURLY.min_mm()), wet: in_step(WET_MM), washout: in_step(WASHOUT_MM) }
    }

    fn classify(&self, mm: f32) -> SkyStep {
        if mm >= self.washout {
            SkyStep::Washout
        } else if mm >= self.wet {
            SkyStep::Wet
        } else if mm >= self.damp {
            SkyStep::Damp
        } else {
            SkyStep::Dry
        }
    }
}
