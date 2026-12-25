//! When direct sun reaches a spot, on a clear day.
//!
//! Moving a pin two metres can change the answer by hours, so the skyline is taken at the
//! pin and eight points a metre away. Sun counts as firm only where every point agrees.
//! Results come in five-minute blocks because finer precision would be false.

use crate::skyline::Skyline;
use crate::solar::{SunPosition, sun_position};
use sl_core::LatLon;

pub const BLOCK_MINUTES: u32 = 5;
/// Below this share of points in sun, a block counts as shade.
const WORTH_MENTIONING: f64 = 0.25;
/// Longest day handled: 24 hours plus the autumn clock change.
const MAX_MINUTES: u32 = 25 * 60;

/// A civil day. The caller owns time zones: pass local midnight as Unix seconds, and
/// 1380, 1440 or 1500 minutes when the clocks change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    pub start_unix: i64,
    pub minutes: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Certainty {
    /// The pin and every point around it are in sun together.
    Firm,
    /// Depends on exactly where you sit: some of the points are in shade.
    Uncertain,
}

/// Minutes after the day's start, always multiples of five.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SunWindow {
    pub from: u32,
    pub to: u32,
    pub certainty: Certainty,
}

/// The sun's position at each minute of a day.
#[must_use]
pub fn sun_track(day: Day, at: LatLon) -> Vec<SunPosition> {
    (0..day.minutes.min(MAX_MINUTES)).map(|m| sun_position(day.start_unix + i64::from(m) * 60, at)).collect()
}

/// Whether the centre of the sun clears this skyline.
#[must_use]
pub fn in_sun(skyline: &Skyline, sun: &SunPosition) -> bool {
    sun.altitude > 0.0 && sun.altitude > skyline.at(sun.azimuth)
}

/// Five-minute windows of sun, in order, adjacent windows differing in certainty.
#[must_use]
pub fn sun_windows(points: &[Skyline], track: &[SunPosition]) -> Vec<SunWindow> {
    if points.is_empty() {
        return Vec::new();
    }
    let blocks: Vec<Option<Certainty>> = track
        .chunks(BLOCK_MINUTES as usize)
        .map(|block| {
            let lit = |sun: &SunPosition| points.iter().filter(|p| in_sun(p, sun)).count();
            let counts: Vec<usize> = block.iter().map(lit).collect();
            let share = counts.iter().sum::<usize>() as f64 / (block.len() * points.len()) as f64;
            let agree = counts.iter().all(|c| *c == 0 || *c == points.len());
            match share {
                // The points agree, so the only question is which five minutes to round to.
                s if agree => (s >= 0.5).then_some(Certainty::Firm),
                s if s >= WORTH_MENTIONING => Some(Certainty::Uncertain),
                _ => None,
            }
        })
        .collect();
    let mut out: Vec<SunWindow> = Vec::new();
    for (i, block) in blocks.iter().enumerate() {
        let Some(certainty) = *block else { continue };
        let from = i as u32 * BLOCK_MINUTES;
        let to = from + BLOCK_MINUTES;
        match out.last_mut() {
            Some(w) if w.to == from && w.certainty == certainty => w.to = to,
            _ => out.push(SunWindow { from, to, certainty }),
        }
    }
    // A lone five-minute "maybe" with shade on both sides is noise, not a sunny spell.
    let touching: Vec<bool> =
        out.iter().map(|w| out.iter().any(|o| o.to == w.from || o.from == w.to)).collect();
    let mut touching = touching.into_iter();
    out.retain(|w| {
        let joined = touching.next().unwrap_or(false);
        joined || w.certainty == Certainty::Firm || w.to - w.from > BLOCK_MINUTES
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREENWICH: LatLon = LatLon { lat: 51.4779, lon: -0.0015 };
    /// 21 March 2027, 00:00 UTC.
    const EQUINOX: Day = Day { start_unix: 1_805_587_200, minutes: 1440 };

    fn open() -> Skyline {
        Skyline::from_slopes(|_| 0.0)
    }

    #[test]
    fn open_field_at_the_equinox_gets_about_twelve_hours() {
        let w = sun_windows(&vec![open(); 9], &sun_track(EQUINOX, GREENWICH));
        let firm: u32 = w.iter().filter(|w| w.certainty == Certainty::Firm).map(|w| w.to - w.from).sum();
        // Published sunrise 06:02 and sunset 18:14, for the upper edge of the disc.
        assert!((715..=735).contains(&firm), "{firm} {w:?}");
        assert!((360..=370).contains(&w[0].from), "{w:?}");
    }

    #[test]
    fn agreement_is_firm_and_disagreement_is_not() {
        let track = sun_track(EQUINOX, GREENWICH);
        let afternoon_only = Skyline::from_slopes(|az| if az < 180.0 { 50.0 } else { 0.0 });
        let mut points = vec![open(); 5];
        points.extend(vec![afternoon_only; 4]);
        let w = sun_windows(&points, &track);
        assert_eq!(w.len(), 2, "{w:?}");
        assert_eq!(w[0].certainty, Certainty::Uncertain);
        assert_eq!(w[1].certainty, Certainty::Firm);
        assert_eq!(w[0].to, w[1].from);
        // The sun crosses due south a little after 12:07 on this date.
        assert!((720..=735).contains(&w[1].from), "{w:?}");
    }

    #[test]
    fn everything_lands_on_five_minutes() {
        let s = Skyline::from_slopes(|az| if (az as u32 / 7).is_multiple_of(2) { 1.0 } else { 0.0 });
        let w = sun_windows(&[s, open()], &sun_track(EQUINOX, GREENWICH));
        assert!(!w.is_empty());
        for x in &w {
            assert!(x.from.is_multiple_of(5) && x.to.is_multiple_of(5) && x.to > x.from);
        }
    }

    #[test]
    fn no_points_or_no_day_is_no_sun() {
        assert!(sun_windows(&[], &sun_track(EQUINOX, GREENWICH)).is_empty());
        assert!(sun_windows(&[open()], &[]).is_empty());
        let absurd = Day { start_unix: 0, minutes: u32::MAX };
        assert_eq!(sun_track(absurd, GREENWICH).len(), 1500);
    }
}
