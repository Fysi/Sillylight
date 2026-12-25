//! Times the way British people say them.
//!
//! Clock times follow the GOV.UK style guide: "5:30pm", and "midnight" and "midday" in words. Days are "today",
//! "tomorrow", then the weekday for six days, then the date.

use sl_core::{Between, LocalClock, UnixTime, say::Context, time::DAY};

const MIDDAY: i64 = 12 * 60;
const MIDNIGHT: i64 = 24 * 60;
/// From here "8pm tonight" sounds more natural than "8pm today".
const EVENING: i64 = 18 * 60;
/// Until here somebody who is awake still calls it "tonight".
const NIGHT_ENDS: i64 = 5 * 60;

const DAY_PARTS: [(&str, i64, i64); 3] =
    [("morning", 6 * 60, MIDDAY), ("afternoon", MIDDAY, EVENING), ("evening", EVENING, MIDNIGHT)];

/// What a clock on the wall shows.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Wall {
    /// Local days since 1970.
    day: i64,
    /// Minutes since local midnight. [`MIDNIGHT`] is the end of `day`.
    minute: i64,
}

/// Finds the words for times, as seen from now.
#[derive(Clone, Copy)]
pub struct When<'a> {
    clock: &'a dyn LocalClock,
    now: UnixTime,
}

impl<'a> When<'a> {
    pub fn new(ctx: &Context<'a>) -> Self {
        Self { clock: ctx.clock, now: ctx.now }
    }

    /// "today", "on Friday", "on 3 January".
    pub fn day(self, t: UnixTime) -> String {
        self.day_name(self.wall(t).day)
    }

    /// For numbers that only cover what is left of a day: "today" until midday, then "for the rest of today".
    pub fn rest_of(self, t: UnixTime) -> String {
        if self.is_well_under_way(t) { "for the rest of today".into() } else { self.day(t) }
    }

    /// The same for something that lasts: "all day today", "for the rest of today".
    pub fn all_of(self, t: UnixTime) -> String {
        if self.is_well_under_way(t) { self.rest_of(t) } else { format!("all day {}", self.day(t)) }
    }

    /// The night that holds `t`: "tonight", "tomorrow night", "on Friday night". A time before midday belongs to
    /// the night before it, or is "this morning" once that night is over.
    pub fn night(self, t: UnixTime) -> String {
        let evening_of = |w: Wall| if w.minute < MIDDAY { w.day - 1 } else { w.day };
        let (at, now) = (self.wall(t), self.wall(self.now));
        let night = evening_of(at);
        let up_late = now.minute < NIGHT_ENDS;
        if up_late && night == now.day - 1 {
            "tonight".into()
        } else if up_late && night == now.day {
            // "Tonight" would be taken for the night that is still going on.
            format!("on {} night", weekday(night))
        } else if at.day == now.day && at.minute < MIDDAY {
            "this morning".into()
        } else {
            self.part_name(night, "night")
        }
    }

    /// "this morning", "tomorrow morning", for a time that is in one.
    pub fn morning(self, t: UnixTime) -> String {
        self.part_name(self.wall(t).day, "morning")
    }

    /// The part of the day that holds `t`, for something that is worst then: "tomorrow afternoon", or the words of
    /// [`When::night`].
    pub fn afternoon_or_night(self, t: UnixTime) -> String {
        let Wall { day, minute } = self.wall(t);
        if (MIDDAY..EVENING).contains(&minute) { self.part_name(day, "afternoon") } else { self.night(t) }
    }

    /// "3:20pm", with no day.
    pub fn clock(self, t: UnixTime) -> String {
        clock_face(self.wall(t).minute)
    }

    /// "3:20pm today", "8pm tonight", "midnight on Friday night".
    pub fn at(self, t: UnixTime) -> String {
        let Wall { day, minute } = self.wall_ending(t);
        let time = clock_face(minute);
        let today = self.wall(self.now).day;
        let after_dark = minute >= EVENING && (day == today || day == today - 1);
        if minute == MIDNIGHT || after_dark {
            format!("{time} {}", self.part_name(day, "night"))
        } else {
            format!("{time} {}", self.day_name(day))
        }
    }

    /// Like [`When::at`], but not to the minute.
    pub fn about(self, t: UnixTime) -> String {
        let at = self.at(t);
        if at.starts_with("midnight") { at } else { format!("about {at}") }
    }

    /// "between 2 and 5pm today".
    pub fn between(self, b: Between) -> String {
        self.stretch(b, "between", "and")
    }

    /// "from 2 to 5pm today".
    pub fn through(self, b: Between) -> String {
        self.stretch(b, "from", "to")
    }

    /// As [`When::between`], but in fewer words when there are some: "tomorrow evening", "just after midnight".
    pub fn loosely(self, b: Between) -> String {
        let (from, to) = (self.wall(b.from), self.wall_ending(b.to));
        if from.day != to.day || to <= from {
            return self.between(b);
        }
        if (from.minute, to.minute) == (0, MIDNIGHT) {
            return self.day_name(from.day);
        }
        // Today's midnight is over: "just after midnight last night" cannot be said of rain to come.
        if from.minute == 0 && to.minute <= 60 && from.day != self.wall(self.now).day {
            return format!("just after {}", self.at(b.from));
        }
        match DAY_PARTS.iter().find(|(_, start, end)| (from.minute, to.minute) == (*start, *end)) {
            Some((part, ..)) => self.part_name(from.day, part),
            None => self.between(b),
        }
    }

    /// For something that goes on through `b`: only its end, if it has already started.
    pub fn during(self, b: Between) -> String {
        if b.contains(self.now) { format!("until {}", self.about(b.to)) } else { self.loosely(b) }
    }

    /// "between 3 and 9 February", "on 5 February".
    pub fn dates(self, earliest: UnixTime, latest: UnixTime) -> String {
        let (from, to) = (self.wall(earliest).day, self.wall(latest).day);
        if to <= from {
            return self.day_name(from);
        }
        let (a, z) = (calendar(from), calendar(to));
        let first = if (a.year, a.month) == (z.year, z.month) { a.day.to_string() } else { self.date(from) };
        format!("between {first} and {}", self.date(to))
    }

    /// Whether `t` is today and the morning is over.
    fn is_well_under_way(self, t: UnixTime) -> bool {
        let now = self.wall(self.now);
        self.wall(t).day == now.day && now.minute >= MIDDAY
    }

    fn wall(self, t: UnixTime) -> Wall {
        let local = t.plus(self.clock.offset_secs(t)).0;
        Wall { day: local.div_euclid(DAY), minute: local.rem_euclid(DAY) / 60 }
    }

    /// Midnight as the end of the day before, because "midnight on Friday" can mean either end of it.
    fn wall_ending(self, t: UnixTime) -> Wall {
        match self.wall(t) {
            Wall { day, minute: 0 } => Wall { day: day - 1, minute: MIDNIGHT },
            wall => wall,
        }
    }

    fn stretch(self, b: Between, first: &str, second: &str) -> String {
        let (from, to) = (self.wall(b.from), self.wall_ending(b.to));
        // Also when the clocks go back: 1am to 1am is an hour long.
        if b.to <= b.from || to <= from {
            let start = self.about(b.from);
            return if start.starts_with("midnight") { format!("at {start}") } else { start };
        }
        if from.day != to.day {
            return format!("{first} {} {second} {}", self.at(b.from), self.at(b.to));
        }
        if (from.minute, to.minute) == (0, MIDNIGHT) {
            return format!("all day {}", self.day_name(from.day));
        }
        let in_words = |minute: i64| minute % MIDDAY == 0;
        let same_half = (from.minute < MIDDAY) == (to.minute < MIDDAY);
        let start = if same_half && !in_words(from.minute) && !in_words(to.minute) {
            digits(from.minute)
        } else {
            clock_face(from.minute)
        };
        let day = if from.minute >= EVENING && from.day == self.wall(self.now).day {
            "tonight".into()
        } else {
            self.day_name(from.day)
        };
        format!("{first} {start} {second} {} {day}", clock_face(to.minute))
    }

    fn day_name(self, day: i64) -> String {
        match day - self.wall(self.now).day {
            0 => "today".into(),
            1 => "tomorrow".into(),
            -1 => "yesterday".into(),
            -6..=6 => format!("on {}", weekday(day)),
            _ => format!("on {}", self.date(day)),
        }
    }

    fn part_name(self, day: i64, part: &str) -> String {
        match (day - self.wall(self.now).day, part) {
            (0, "night") => "tonight".into(),
            (-1, "night") => "last night".into(),
            (0, _) => format!("this {part}"),
            (1, _) => format!("tomorrow {part}"),
            (-1, _) => format!("yesterday {part}"),
            (-6..=6, _) => format!("on {} {part}", weekday(day)),
            _ => format!("on the {part} of {}", self.date(day)),
        }
    }

    /// "3 January", with the year only when it is a year or more away.
    fn date(self, day: i64) -> String {
        let c = calendar(day);
        let date = format!("{} {}", c.day, month(c.month));
        let days_away = (day - self.wall(self.now).day).abs();
        if days_away < 365 { date } else { format!("{date} {}", c.year) }
    }
}

fn calendar(day: i64) -> sl_core::time::Civil {
    UnixTime(day.saturating_mul(DAY)).civil()
}

/// "3pm", "3:20pm", "midday", "midnight".
fn clock_face(minute: i64) -> String {
    match minute {
        0 | MIDNIGHT => "midnight".into(),
        MIDDAY => "midday".into(),
        _ => format!("{}{}", digits(minute), if minute < MIDDAY { "am" } else { "pm" }),
    }
}

/// "3" or "3:20".
fn digits(minute: i64) -> String {
    let hour = match minute / 60 % 12 {
        0 => 12,
        hour => hour,
    };
    match minute % 60 {
        0 => hour.to_string(),
        past => format!("{hour}:{past:02}"),
    }
}

fn weekday(day: i64) -> &'static str {
    // 1 January 1970 was a Thursday.
    match day.rem_euclid(7) {
        0 => "Thursday",
        1 => "Friday",
        2 => "Saturday",
        3 => "Sunday",
        4 => "Monday",
        5 => "Tuesday",
        _ => "Wednesday",
    }
}

fn month(number: i64) -> &'static str {
    match number {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        _ => "December",
    }
}
