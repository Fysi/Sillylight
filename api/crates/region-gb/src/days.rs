//! Dates people plan around: bank holidays, and a few that everyone knows.

use crate::{clock, places};
use sl_core::{
    Between, Cell, UnixTime,
    region::{Credited, SpecialDay},
    time::{Civil, DAY},
};

/// Local hours of a day out.
const FROM: i64 = 10;
const TO: i64 = 18;
const ENGLAND: &str = "England";
const WALES: &str = "Wales";
const SCOTLAND: &str = "Scotland";
const NORTHERN_IRELAND: &str = "Northern Ireland";
const NOT_SCOTLAND: &[&str] = &[ENGLAND, WALES, NORTHERN_IRELAND];
const ALL: &[&str] = &[];

/// The days of the coming year that count at a place, soonest first. Holidays that only some nations have say which.
///
/// Today is still in it until its daytime hours begin.
pub fn special_days(cell: Cell, after: UnixTime) -> Credited<SpecialDay> {
    let nation = places::nation(cell);
    let this_year = clock::local_date(after).civil().year;
    let mut items: Vec<_> = (this_year..=this_year + 1)
        .flat_map(days_of)
        .filter(|day| day.only.is_empty() || day.only.contains(&nation))
        .map(|day| SpecialDay {
            window: Between::new(clock::at(day.date, FROM), clock::at(day.date, TO)),
            name: day.name(),
        })
        .filter(|day| day.window.from > after && day.window.from.since(after) <= 365 * DAY)
        .collect();
    items.sort_by_key(|day| day.window.from);
    Credited { items, sources: Vec::new() }
}

struct Day {
    title: String,
    /// Midnight UTC of the day.
    date: UnixTime,
    /// The nations that have it, or [`ALL`].
    only: &'static [&'static str],
}

impl Day {
    fn new(title: &str, date: UnixTime, only: &'static [&'static str]) -> Self {
        Self { title: title.to_owned(), date, only }
    }

    fn name(&self) -> String {
        match self.only {
            [] => self.title.clone(),
            [one] => format!("{} ({one})", self.title),
            [first @ .., last] => format!("{} ({} and {last})", self.title, first.join(", ")),
        }
    }
}

/// Holidays that somebody announced for one year only. The government's list has them about a year ahead.
const ONE_OFF: [(i64, i64, i64, &str, &[&str]); 1] = [(2026, 6, 15, "World Cup bank holiday", &[SCOTLAND])];

/// The bank holidays that <https://www.gov.uk/bank-holidays> lists, by the rules behind them. Also Bonfire Night, New
/// Year's Eve, and Christmas Day, Boxing Day and New Year's Day themselves when the day off is another one.
fn days_of(year: i64) -> Vec<Day> {
    let on = |month, day| date(year, month, day);
    let easter = easter(year);
    let new_year = weekday_from(on(1, 1));
    let christmas = on(12, 25);
    // On a weekend, Boxing Day keeps a Monday to itself and Christmas Day moves to the Tuesday.
    let boxing = weekday_from(on(12, 26));
    let (christmas_off, boxing_off) = match weekday(christmas) {
        SATURDAY => (on(12, 27), on(12, 28)),
        SUNDAY => (on(12, 27), boxing),
        _ => (christmas, boxing),
    };
    let mut days = vec![
        Day::new("New Year's Day", on(1, 1), ALL),
        Day::new("Good Friday", easter.plus(-2 * DAY), ALL),
        Day::new("Easter Monday", easter.plus(DAY), NOT_SCOTLAND),
        Day::new("Early May bank holiday", monday_from(on(5, 1)), ALL),
        Day::new("Spring bank holiday", monday_from(on(5, 25)), ALL),
        Day::new("Summer bank holiday", monday_from(on(8, 1)), &[SCOTLAND]),
        Day::new("Summer bank holiday", monday_from(on(8, 25)), NOT_SCOTLAND),
        Day::new("Bonfire Night", on(11, 5), ALL),
        Day::new("Christmas Day", christmas, ALL),
        Day::new("Boxing Day", on(12, 26), ALL),
        Day::new("New Year's Eve", on(12, 31), ALL),
    ];
    let mut moves = |title, own, off, only| {
        if own != off {
            days.push(Day::new(&format!("{title} bank holiday"), off, only));
        } else if !only.is_empty() {
            days.push(Day::new(title, own, only));
        }
    };
    moves("New Year's Day", on(1, 1), new_year, ALL);
    moves("2 January", on(1, 2), weekday_from(new_year.plus(DAY)), &[SCOTLAND]);
    moves("St Patrick's Day", on(3, 17), weekday_from(on(3, 17)), &[NORTHERN_IRELAND]);
    moves("Battle of the Boyne", on(7, 12), weekday_from(on(7, 12)), &[NORTHERN_IRELAND]);
    moves("St Andrew's Day", on(11, 30), weekday_from(on(11, 30)), &[SCOTLAND]);
    moves("Christmas Day", christmas, christmas_off, ALL);
    moves("Boxing Day", on(12, 26), boxing_off, ALL);
    let one_off = ONE_OFF.iter().filter(|(y, ..)| *y == year);
    days.extend(one_off.map(|(_, month, day, title, only)| Day::new(title, on(*month, *day), only)));
    days
}

const MONDAY: i64 = 0;
const SATURDAY: i64 = 5;
const SUNDAY: i64 = 6;

/// 0 for Monday. The first of January 1970 was a Thursday.
fn weekday(date: UnixTime) -> i64 {
    (date.0.div_euclid(DAY) + 3).rem_euclid(7)
}

/// That day, or the Monday after it if it is on a weekend.
fn weekday_from(date: UnixTime) -> UnixTime {
    if weekday(date) >= SATURDAY { monday_from(date) } else { date }
}

/// That day if it is a Monday, or the next one.
fn monday_from(date: UnixTime) -> UnixTime {
    date.plus((MONDAY - weekday(date)).rem_euclid(7) * DAY)
}

/// Easter Sunday in the Gregorian calendar, by the method of Meeus, Jones and Butcher.
fn easter(year: i64) -> UnixTime {
    let (a, b, c) = (year % 19, year / 100, year % 100);
    let h = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
    let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let n = h + l - 7 * m + 114;
    date(year, n / 31, n % 31 + 1)
}

fn date(year: i64, month: i64, day: i64) -> UnixTime {
    let midnight = Civil { year, month, day, hour: 0, minute: 0, second: 0 };
    UnixTime::from_civil(midnight).unwrap_or(UnixTime(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_core::LatLon;

    const LONDON: LatLon = LatLon { lat: 51.5, lon: -0.12 };
    const CARDIFF: LatLon = LatLon { lat: 51.48, lon: -3.18 };
    const EDINBURGH: LatLon = LatLon { lat: 55.95, lon: -3.2 };
    const BELFAST: LatLon = LatLon { lat: 54.6, lon: -5.93 };

    fn days(place: LatLon, after: &str) -> Vec<SpecialDay> {
        let found = special_days(Cell::containing(place), UnixTime::parse(after).unwrap());
        assert!(found.sources.is_empty());
        found.items
    }

    /// Month and day of what falls in a year, without the days that are no bank holiday that year.
    fn holidays(place: LatLon, year: i64, not_off: &[&str]) -> Vec<String> {
        let days = days(place, &format!("{}-12-31T23:00:00Z", year - 1));
        let prefix = format!("{year}-");
        let off = days.iter().filter(|d| !not_off.contains(&d.name.as_str()));
        off.filter_map(|d| Some(d.window.from.date().strip_prefix(&prefix)?.to_owned())).collect()
    }

    /// The government's own list, from `bank-holidays.json` in github.com/alphagov/frontend, December 2026.
    #[test]
    fn it_agrees_with_the_published_lists() {
        let published = [
            (LONDON, 2026, "01-01 04-03 04-06 05-04 05-25 08-31 12-25 12-28"),
            (EDINBURGH, 2026, "01-01 01-02 04-03 05-04 05-25 06-15 08-03 11-30 12-25 12-28"),
            (BELFAST, 2026, "01-01 03-17 04-03 04-06 05-04 05-25 07-13 08-31 12-25 12-28"),
            (LONDON, 2027, "01-01 03-26 03-29 05-03 05-31 08-30 12-27 12-28"),
            (EDINBURGH, 2027, "01-01 01-04 03-26 05-03 05-31 08-02 11-30 12-27 12-28"),
            (BELFAST, 2027, "01-01 03-17 03-26 03-29 05-03 05-31 07-12 08-30 12-27 12-28"),
            // New Year's Day on a Saturday.
            (LONDON, 2028, "01-03 04-14 04-17 05-01 05-29 08-28 12-25 12-26"),
            (EDINBURGH, 2028, "01-03 01-04 04-14 05-01 05-29 08-07 11-30 12-25 12-26"),
        ];
        for (place, year, dates) in published {
            let mut not_off = vec!["Bonfire Night", "New Year's Eve"];
            not_off.extend(match year {
                2026 => vec!["Boxing Day"],
                2027 => vec!["Christmas Day", "Boxing Day"],
                _ => vec!["New Year's Day"],
            });
            assert_eq!(holidays(place, year, &not_off).join(" "), dates, "{year} at {place:?}");
        }
        assert_eq!(holidays(CARDIFF, 2027, &[]), holidays(LONDON, 2027, &[]));
    }

    /// The days off that gov.uk gave for Scotland at the end of 2022. The next Christmas on a Sunday is in 2033.
    #[test]
    fn christmas_and_new_year_on_a_sunday() {
        let found = days(EDINBURGH, "2022-12-24T12:00:00Z");
        let first: Vec<_> = found[..7].iter().map(|d| (d.name.as_str(), d.window.from.date())).collect();
        let wanted = [
            ("Christmas Day", "2022-12-25"),
            ("Boxing Day", "2022-12-26"),
            ("Christmas Day bank holiday", "2022-12-27"),
            ("New Year's Eve", "2022-12-31"),
            ("New Year's Day", "2023-01-01"),
            ("New Year's Day bank holiday", "2023-01-02"),
            ("2 January bank holiday (Scotland)", "2023-01-03"),
        ];
        assert_eq!(first, wanted.map(|(name, date)| (name, date.to_owned())));
    }

    #[test]
    fn labels_say_who_has_the_day_off() {
        let names =
            |place| days(place, "2026-12-24T12:00:00Z").into_iter().map(|d| d.name).collect::<Vec<_>>();
        let scottish = names(EDINBURGH);
        assert_eq!(
            scottish[..7],
            [
                "Christmas Day",
                "Boxing Day",
                "Boxing Day bank holiday",
                "New Year's Eve",
                "New Year's Day",
                "2 January bank holiday (Scotland)",
                "Good Friday"
            ]
        );
        assert!(!scottish.iter().any(|name| name.starts_with("Easter Monday")));
        let english = names(LONDON);
        assert!(english.contains(&"Easter Monday (England, Wales and Northern Ireland)".to_owned()));
        assert!(!english.iter().any(|name| name.contains("(Scotland)")));
        assert!(names(BELFAST).contains(&"St Patrick's Day (Northern Ireland)".to_owned()));
        assert!(english.contains(&"Bonfire Night".to_owned()));
    }

    #[test]
    fn a_day_is_its_local_daytime_and_the_next_one_comes_first() {
        let coming = days(LONDON, "2027-05-03T08:59:59Z");
        assert!(coming.is_sorted_by_key(|d| d.window.from));
        // 10:00 to 18:00 in summer time.
        let first = &coming[0];
        assert_eq!(first.name, "Early May bank holiday");
        assert_eq!(first.window.from.rfc3339(), "2027-05-03T09:00:00Z");
        assert_eq!(first.window.to.rfc3339(), "2027-05-03T17:00:00Z");
        assert_eq!(days(LONDON, "2027-05-03T09:00:00Z")[0].name, "Spring bank holiday");
        // No further than a moment may be ahead.
        assert!(coming.last().unwrap().window.from.date().starts_with("2028-05-01"));
    }
}
