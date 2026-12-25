//! Numbers and counts in words, with the right singulars.

use sl_core::{Chance, RainEvent};

/// Miles an hour in a metre a second: 3600 / 1609.344.
const MPH: f32 = 2.236_936;

/// "a 70% chance", "an 80% chance".
pub fn chance(c: Chance) -> String {
    let percent = c.percent();
    // Eighty and eighty-five start with a vowel. So would 8, 11 and 18, which are not steps of five.
    let article = if matches!(percent, 80..=89) { "an" } else { "a" };
    format!("{article} {percent}% chance")
}

/// More likely than not.
pub const fn is_likely(c: Chance) -> bool {
    c.percent() > 50
}

/// "likely" or "possible".
pub const fn likely(c: Chance) -> &'static str {
    if is_likely(c) { "likely" } else { "possible" }
}

/// "0.5mm".
pub fn amount(event: RainEvent) -> String {
    format!("{}mm", f32::from(event.min_mm_e2) / 100.0)
}

/// "12,345".
pub fn count(n: u32) -> String {
    match (n / 1000, n % 1000) {
        (0, rest) => rest.to_string(),
        (thousands, rest) => format!("{},{rest:03}", count(thousands)),
    }
}

/// "minus 3". A small minus sign is easy to miss.
pub fn degrees(c: i16) -> String {
    if c < 0 { format!("minus {}", c.unsigned_abs()) } else { c.to_string() }
}

/// To the nearest 5 mph, since a gust is never known better. `None` when there is no sensible number.
pub fn mph(ms: f32) -> Option<i64> {
    whole(ms * MPH / 5.0).map(|fives| fives.saturating_mul(5))
}

/// "an hour", "6 hours". Anything under an hour is called an hour. `None` when there is no sensible number.
pub fn hours(h: f32) -> Option<String> {
    let known = (h > 0.0).then_some(h.max(1.0))?;
    whole(known).map(|h| if h == 1 { "an hour".into() } else { format!("{h} hours") })
}

/// "1 metre", "3 metres".
pub fn metres(m: f32) -> Option<String> {
    whole(m).map(|m| if m == 1 { "1 metre".into() } else { format!("{m} metres") })
}

/// Rounded, and `None` unless that leaves something above zero.
#[allow(clippy::cast_possible_truncation, reason = "a cast from a float saturates")]
fn whole(x: f32) -> Option<i64> {
    let rounded = x.round();
    (rounded.is_finite() && rounded >= 1.0).then_some(rounded as i64)
}

/// The nearest of eight directions, for degrees clockwise from north.
pub fn compass(bearing_deg: f32) -> Option<&'static str> {
    Some(match whole(bearing_deg.rem_euclid(360.0) / 45.0) {
        Some(1) => "north-east",
        Some(2) => "east",
        Some(3) => "south-east",
        Some(4) => "south",
        Some(5) => "south-west",
        Some(6) => "west",
        Some(7) => "north-west",
        _ if bearing_deg.is_finite() => "north",
        _ => return None,
    })
}

/// "13 of 18 versions stay dry". `None` when there are none to count.
pub fn versions(n: u32, of: u32, one: &str, many: &str) -> Option<String> {
    Some(match (n.min(of), of) {
        (_, 0) => return None,
        (0, 1) => format!("the only version does not {many}"),
        (_, 1) => format!("the only version {one}"),
        (0, 2) => format!("neither version {one}"),
        (2, 2) => format!("both versions {many}"),
        (0, _) => format!("none of the {} versions {many}", count(of)),
        (n, _) if n == of => format!("all {} versions {many}", count(of)),
        (1, _) => format!("1 of {} versions {one}", count(of)),
        (n, _) => format!("{} of {} versions {many}", count(n), count(of)),
    })
}

/// "37 of our 41 firm calls right, and 3 more could not be judged". Only firm ones are scored, see
/// [`Chance::is_firm`]. `None` when there are none to count.
pub fn calls(right: u32, of: u32, undecided: u32) -> Option<String> {
    let all = |verdict: &str| match (of, undecided) {
        (1, 0) => format!("our only firm call {verdict}"),
        (2, 0) => format!("both our firm calls {verdict}"),
        (_, 0) => format!("all {} of our firm calls {verdict}", count(of)),
        // Not "all of ours", because there were more.
        (1, _) => format!("1 firm call {verdict}"),
        _ => format!("{} firm calls {verdict}", count(of)),
    };
    let judged = match right {
        _ if of == 0 => return None,
        0 => all("wrong"),
        right if right >= of => all("right"),
        right => format!("{} of our {} firm calls right", count(right), count(of)),
    };
    let more = format!(", and {} more could not be judged", count(undecided));
    Some(if undecided == 0 { judged } else { judged + &more })
}

/// "rained 34 times in 50". `None` when there are none to count.
pub fn rained(times: u32, of: u32) -> Option<String> {
    let every_time = match of {
        0 => return None,
        1 => "that one time".into(),
        2 => "both times".into(),
        _ => format!("all {} times", count(of)),
    };
    Some(match times {
        0 => format!("stayed dry {every_time}"),
        times if times >= of => format!("rained {every_time}"),
        1 => format!("rained once in {}", count(of)),
        2 => format!("rained twice in {}", count(of)),
        times => format!("rained {} times in {}", count(times), count(of)),
    })
}
