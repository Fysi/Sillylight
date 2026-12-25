//! Local calendar days, and the temperature line under the headline.

use crate::{
    Scene,
    forecast::Day,
    near_hours::{ahead, local_day},
    near_rain::Rain,
    near_sun::rise_and_set,
};
use sl_core::{Between, Chance, NearForecast, RainEvent, Say, UnixTime, time::HOUR};

/// More days than any near forecast has, so that a broken one cannot ask for a thousand.
const MAX_DAYS: usize = 16;
/// From this local hour on, three hours before most people sleep, tomorrow's temperatures are the useful ones. Our
/// judgement.
const TODAY_IS_OVER: i64 = 20;

/// Today, and then every day that the forecast has a number for.
pub fn days(scene: Scene<'_>, near: &NearForecast) -> Vec<Day> {
    let last = near.hours.iter().map(|hour| hour.at).max();
    let first = local_day(scene.clock, scene.now);
    let next = |day: &Between| Some(local_day(scene.clock, day.to));
    let all = std::iter::successors(Some(first), next).take(MAX_DAYS);
    let mut days: Vec<Day> = all
        .take_while(|day| last.is_some_and(|last| last >= day.from))
        .map(|day| one_day(scene, near, day))
        .collect();
    // The forecast ends in the middle of a day, and a row without numbers tells nobody anything.
    let known = days.iter().rposition(|day| day.low_c.is_some() || day.rain.is_some());
    days.truncate(known.map_or(1, |last| last + 1));
    days
}

fn one_day(scene: Scene<'_>, near: &NearForecast, day: Between) -> Day {
    let is_today = day.contains(scene.now);
    let numbers_for = if is_today { Between::new(scene.now.hour_floor(), day.to) } else { day };
    let (low_c, high_c) = low_and_high(near, numbers_for).unzip();
    let rain = if is_today { rain_later_today(scene, near, numbers_for) } else { rain_over(near, day) };
    let snow = likeliest_snow(near, numbers_for);
    let (sunrise, sunset) = rise_and_set(day, scene.cell.centre());
    // `date` works in UTC, so shift the time to make UTC show the local date.
    let date = day.from.plus(scene.clock.offset_secs(day.from)).date();
    Day { date, from: day.from, to: day.to, low_c, high_c, rain, snow, sunrise, sunset }
}

/// Of the hourly medians. `None` unless every hour is there, because the missing one could be the coldest.
pub fn low_and_high(near: &NearForecast, window: Between) -> Option<(i16, i16)> {
    let temp = |at| near.hour_at(at)?.temp_c.map(|spread| spread.p50).filter(|c| c.is_finite());
    let temps = hours(window).map(temp).collect::<Option<Vec<f32>>>()?;
    let low = temps.iter().copied().reduce(f32::min)?;
    let high = temps.iter().copied().reduce(f32::max)?;
    Some((whole_degrees(low), whole_degrees(high)))
}

/// `None` unless every hour is there, because the missing one could be the snowy one.
fn likeliest_snow(near: &NearForecast, window: Between) -> Option<Chance> {
    let snow = |at| near.hour_at(at)?.snow.map(Chance::from);
    hours(window).map(snow).collect::<Option<Vec<Chance>>>()?.into_iter().max()
}

fn hours(window: Between) -> impl Iterator<Item = UnixTime> {
    (0..).map(move |n| window.from.plus(n * HOUR)).take_while(move |at| *at < window.to)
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

/// No window is published for just the hours that are left, so this is the highest chance published for any part of
/// them, as in the headline.
fn rain_later_today(scene: Scene<'_>, near: &NearForecast, rest: Between) -> Option<Chance> {
    let rain = Rain::new(near, &ahead(scene, near));
    let hours = 0..usize::try_from(rest.seconds() / HOUR).ok()?;
    // An upper bound exists only when every hour is covered.
    rain.at_most(&hours)?;
    Some(rain.at_least(&hours)?.chance.into())
}

/// The rest of today, or tomorrow once today is nearly over.
pub fn temperatures(scene: Scene<'_>, near: &NearForecast) -> Option<Say> {
    let today = local_day(scene.clock, scene.now);
    let is_over = scene.clock.local(scene.now).hour >= TODAY_IS_OVER;
    let tomorrow = local_day(scene.clock, today.to);
    let ahead = if is_over { tomorrow } else { Between::new(scene.now.hour_floor(), today.to) };
    let (low_c, high_c) = low_and_high(near, ahead)?;
    Some(Say::Temperatures { low_c, high_c, day: ahead.from.max(scene.now) })
}
