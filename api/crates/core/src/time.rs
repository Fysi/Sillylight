//! UTC timestamps as whole seconds since 1970, plus the text forms the sources use.
//! Nothing here reads a clock. "Now" is always an argument.

use crate::{Error, Result};
use serde::{Deserialize, Serialize};

/// Seconds since 1970-01-01T00:00:00Z.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UnixTime(pub i64);

/// Seconds in a minute.
pub const MINUTE: i64 = 60;
/// Seconds in an hour.
pub const HOUR: i64 = 3600;
/// Seconds in a day.
pub const DAY: i64 = 86_400;

/// Calendar parts of a [`UnixTime`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct Civil {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
}

impl UnixTime {
    /// Builds a time from calendar parts, rejecting dates that do not exist.
    pub fn from_civil(c: Civil) -> Option<Self> {
        let in_range = (1970..=9999).contains(&c.year)
            && (1..=12).contains(&c.month)
            && (1..=31).contains(&c.day)
            && (0..24).contains(&c.hour)
            && (0..60).contains(&c.minute)
            && (0..60).contains(&c.second);
        if !in_range {
            return None;
        }
        // Days from civil, after Howard Hinnant: the year starts in March so leap days come last.
        let y = if c.month <= 2 { c.year - 1 } else { c.year };
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let doy = (153 * ((c.month + 9) % 12) + 2) / 5 + c.day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        let t = Self(days * 86_400 + c.hour * HOUR + c.minute * 60 + c.second);
        (t.civil() == c).then_some(t)
    }

    /// Splits into calendar parts.
    pub fn civil(self) -> Civil {
        let days = self.0.div_euclid(86_400);
        let secs = self.0.rem_euclid(86_400);
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        Civil {
            year: yoe + era * 400 + i64::from(month <= 2),
            month,
            day: doy - (153 * mp + 2) / 5 + 1,
            hour: secs / HOUR,
            minute: secs % HOUR / 60,
            second: secs % 60,
        }
    }

    /// Parses any digits-only layout of `YYYYMMDDHHMM[SS]`, ignoring `-`, `:`, `T` and `Z`.
    ///
    /// Covers `20261225T0930Z`, `202612250945` and `2026-12-25T07:00:00Z`.
    pub fn parse(text: &str) -> Result<Self> {
        let bad = || Error::InvalidInput("not a UTC time");
        let mut digits = [0i64; 14];
        let mut n = 0;
        for c in text.chars() {
            match c {
                '-' | ':' | 'T' | 'Z' => {}
                _ => {
                    let d = c.to_digit(10).ok_or_else(bad)?;
                    *digits.get_mut(n).ok_or_else(bad)? = i64::from(d);
                    n += 1;
                }
            }
        }
        if n != 12 && n != 14 {
            return Err(bad());
        }
        let num = |a: usize, b: usize| digits.iter().take(b).skip(a).fold(0, |s, d| s * 10 + d);
        Self::from_civil(Civil {
            year: num(0, 4),
            month: num(4, 6),
            day: num(6, 8),
            hour: num(8, 10),
            minute: num(10, 12),
            second: num(12, 14),
        })
        .ok_or_else(bad)
    }

    /// `20261225T0930Z`, as used in file names.
    pub fn stamp(self) -> String {
        let c = self.civil();
        format!("{:04}{:02}{:02}T{:02}{:02}Z", c.year, c.month, c.day, c.hour, c.minute)
    }

    /// `202612250930`, as used by the radar and observation buckets.
    pub fn compact(self) -> String {
        let c = self.civil();
        format!("{:04}{:02}{:02}{:02}{:02}", c.year, c.month, c.day, c.hour, c.minute)
    }

    /// `2026/12/25`, as used in key prefixes.
    pub fn day_path(self) -> String {
        let c = self.civil();
        format!("{:04}/{:02}/{:02}", c.year, c.month, c.day)
    }

    /// `2026-12-25T09:30:00Z`, the form the API speaks.
    pub fn rfc3339(self) -> String {
        let c = self.civil();
        format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", c.year, c.month, c.day, c.hour, c.minute, c.second)
    }

    /// `2026-12-25`.
    pub fn date(self) -> String {
        let c = self.civil();
        format!("{:04}-{:02}-{:02}", c.year, c.month, c.day)
    }

    /// Midnight UTC at the start of `2026-12-25`.
    pub fn parse_date(text: &str) -> Result<Self> {
        let bad = Error::InvalidInput("dates look like 2026-12-25");
        let shaped =
            text.len() == 10 && text.bytes().enumerate().all(|(i, b)| (b == b'-') == (i == 4 || i == 7));
        if !shaped {
            return Err(bad);
        }
        Self::parse(&format!("{text}T0000Z")).map_err(|_| bad)
    }

    /// Seconds from `earlier` to `self`. Negative if `self` is first.
    pub const fn since(self, earlier: Self) -> i64 {
        self.0.saturating_sub(earlier.0)
    }

    /// Midnight UTC at or before this time.
    pub const fn day_floor(self) -> Self {
        Self(self.0.div_euclid(DAY) * DAY)
    }

    /// Start of the clock hour that holds this time.
    pub fn hour_floor(self) -> Self {
        Self(self.0.div_euclid(HOUR) * HOUR)
    }

    /// This time moved by a number of seconds.
    pub fn plus(self, seconds: i64) -> Self {
        Self(self.0.saturating_add(seconds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn parses_every_bucket_spelling() {
        let want = UnixTime(1_798_191_000); // Python: datetime(2026,12,25,9,30,tzinfo=utc).timestamp()
        for s in ["20261225T0930Z", "202612250930", "2026-12-25T09:30:00Z", "20261225T093000Z"] {
            assert_eq!(UnixTime::parse(s).unwrap(), want, "{s}");
        }
        assert_eq!(want.stamp(), "20261225T0930Z");
        assert_eq!(want.compact(), "202612250930");
        assert_eq!(want.day_path(), "2026/12/25");
    }

    #[test]
    fn rejects_dates_that_do_not_exist() {
        for s in
            ["", "20260230T0000Z", "20261301T0000Z", "20261225T2400Z", "2026122509", "2026-12-25T09:30+01"]
        {
            assert!(UnixTime::parse(s).is_err(), "{s}");
        }
        assert!(UnixTime::parse("20280229T0000Z").is_ok());
        assert!(UnixTime::parse("21000229T0000Z").is_err());
    }

    proptest! {
        #[test]
        fn civil_round_trips(t in 0i64..253_402_300_799) {
            prop_assert_eq!(UnixTime::from_civil(UnixTime(t).civil()), Some(UnixTime(t)));
        }
    }
}
