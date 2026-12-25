//! British Summer Time, by the rule in the Summer Time Order 2002: it starts at 01:00 UTC on the last Sunday in
//! March and ends at 01:00 UTC on the last Sunday in October.

use sl_core::{
    UnixTime,
    time::{Civil, DAY, HOUR},
};

pub fn offset_secs(t: UnixTime) -> i64 {
    let year = t.civil().year;
    let summer = last_sunday(year, 3).zip(last_sunday(year, 10));
    if summer.is_some_and(|(from, to)| from <= t && t < to) { HOUR } else { 0 }
}

/// The local calendar day, as midnight UTC of the same date.
pub fn local_date(t: UnixTime) -> UnixTime {
    t.plus(offset_secs(t)).day_floor()
}

/// The moment when clocks show `hour` on a day from [`local_date`]. For hours from 2 on, when no change is under way.
pub fn at(date: UnixTime, hour: i64) -> UnixTime {
    let t = date.plus(hour * HOUR);
    t.plus(-offset_secs(t))
}

/// 01:00 UTC on the last Sunday of a month with 31 days.
fn last_sunday(year: i64, month: i64) -> Option<UnixTime> {
    let last = UnixTime::from_civil(Civil { year, month, day: 31, hour: 1, minute: 0, second: 0 })?;
    // 1 January 1970 was a Thursday, so day 3 was the first Sunday.
    let days_since_sunday = (last.0.div_euclid(DAY) - 3).rem_euclid(7);
    Some(last.plus(-days_since_sunday * DAY))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_hours_follow_the_clock() {
        let day = |text| UnixTime::parse_date(text).unwrap();
        assert_eq!(at(day("2026-07-01"), 18).rfc3339(), "2026-07-01T17:00:00Z");
        assert_eq!(at(day("2026-12-25"), 18).rfc3339(), "2026-12-25T18:00:00Z");
        // The days on which the clocks change.
        assert_eq!(at(day("2026-03-29"), 6).rfc3339(), "2026-03-29T05:00:00Z");
        assert_eq!(at(day("2026-10-25"), 6).rfc3339(), "2026-10-25T06:00:00Z");
        let late = UnixTime::parse("2026-07-01T23:30:00Z").unwrap();
        assert_eq!(local_date(late), day("2026-07-02"));
    }

    #[test]
    fn the_clocks_change_when_the_government_says() {
        // gov.uk/when-do-the-clocks-change
        for (last_winter_second, summer) in [
            ("2026-03-29T00:59:59Z", true),
            ("2026-10-25T00:59:59Z", false),
            ("2027-03-28T00:59:59Z", true),
            ("2027-10-31T00:59:59Z", false),
        ] {
            let t = UnixTime::parse(last_winter_second).unwrap();
            assert_eq!(offset_secs(t), if summer { 0 } else { HOUR }, "{last_winter_second}");
            assert_eq!(offset_secs(t.plus(1)), if summer { HOUR } else { 0 }, "{last_winter_second}");
        }
    }
}
