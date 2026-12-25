//! Local calendar days, and the temperature line under the headline.

use crate::{
    Scene,
    forecast::Day,
    near_hours::{is_awake, local_day},
    near_sun::rise_and_set,
};
use sl_core::{Between, Chance, NearForecast, RainEvent, Say, UnixTime, time::HOUR};

/// More days than any near forecast has, so that a broken one cannot ask for a thousand.
const MAX_DAYS: usize = 16;
/// With fewer waking hours than this left today, tomorrow's temperatures are the useful ones.
const TODAY_IS_OVER_H: i64 = 3;

/// The days that the forecast reaches, starting with today.
pub fn days(scene: Scene<'_>, near: &NearForecast) -> Vec<Day> {
    let last = near.hours.iter().map(|hour| hour.at).max();
    let first = local_day(scene.clock, scene.now);
    let next = |day: &Between| Some(local_day(scene.clock, day.to));
    let all = std::iter::successors(Some(first), next).take(MAX_DAYS);
    all.take_while(|day| last.is_some_and(|last| last >= day.from))
        .map(|day| one_day(scene, near, day))
        .collect()
}

fn one_day(scene: Scene<'_>, near: &NearForecast, day: Between) -> Day {
    let (low_c, high_c) = low_and_high(near, day).unzip();
    let (sunrise, sunset) = rise_and_set(day, scene.cell.centre());
    // `date` works in UTC, so shift the time to make UTC show the local date.
    let date = day.from.plus(scene.clock.offset_secs(day.from)).date();
    Day { date, from: day.from, to: day.to, low_c, high_c, rain: rain_over(near, day), sunrise, sunset }
}

/// Of the hourly medians. `None` unless every hour is there, because the missing one could be the coldest.
pub fn low_and_high(near: &NearForecast, window: Between) -> Option<(i16, i16)> {
    let starts = (0..).map(|n| window.from.plus(n * HOUR)).take_while(|at| *at < window.to);
    let temp = |at| near.hour_at(at)?.temp_c.map(|spread| spread.p50).filter(|c| c.is_finite());
    let temps = starts.map(temp).collect::<Option<Vec<f32>>>()?;
    let low = temps.iter().copied().reduce(f32::min)?;
    let high = temps.iter().copied().reduce(f32::max)?;
    Some((whole_degrees(low), whole_degrees(high)))
}

#[allow(clippy::cast_possible_truncation, reason = "a cast from a float stops at the ends of the range")]
pub fn whole_degrees(c: f32) -> i16 {
    c.round() as i16
}

/// Only a window published for exactly this day. Days of 23 and 25 hours have none.
fn rain_over(near: &NearForecast, day: Between) -> Option<Chance> {
    let mut published = near.windows.iter().filter(|w| w.window == day);
    published.find_map(|w| w.odds.chance_of(RainEvent::over(24))).map(Chance::from)
}

/// The rest of today, or tomorrow once today is nearly over.
pub fn temperatures(scene: Scene<'_>, near: &NearForecast) -> Option<Say> {
    let today = local_day(scene.clock, scene.now);
    let is_over = !is_awake(scene.clock, scene.now.plus(TODAY_IS_OVER_H * HOUR))
        || scene.now.plus(TODAY_IS_OVER_H * HOUR) >= today.to;
    let tomorrow = local_day(scene.clock, today.to);
    let ahead = if is_over { tomorrow } else { Between::new(scene.now.hour_floor(), today.to) };
    let (low_c, high_c) = low_and_high(near, ahead)?;
    let day: UnixTime = ahead.from.max(scene.now);
    Some(Say::Temperatures { low_c, high_c, day })
}
