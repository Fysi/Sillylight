use serde::{Deserialize, Serialize};

/// Kill switch for WeatherNext 3. Anything not recognised means `Off`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Wn3Mode {
    /// Fetch, score and blend.
    On,
    /// Fetch and score privately. Nothing public changes.
    ScoreOnly,
    /// Do not fetch, do not blend. Stored rows should be purged.
    #[default]
    Off,
}

impl Wn3Mode {
    /// Reads the `WN3_MODE` setting. A missing or misspelt value switches the provider off.
    pub fn from_setting(value: Option<&str>) -> Self {
        match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
            Some("on") => Self::On,
            Some("score-only") => Self::ScoreOnly,
            _ => Self::Off,
        }
    }

    pub fn may_fetch(self) -> bool {
        self != Self::Off
    }

    pub fn may_blend(self) -> bool {
        self == Self::On
    }

    /// Stored WeatherNext 3 rows must be deleted in this mode.
    pub fn must_purge(self) -> bool {
        self == Self::Off
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fails_closed() {
        for v in [None, Some(""), Some("true"), Some("1"), Some("off"), Some("onn"), Some("ON!")] {
            assert_eq!(Wn3Mode::from_setting(v), Wn3Mode::Off, "{v:?}");
        }
        assert_eq!(Wn3Mode::from_setting(Some(" ON ")), Wn3Mode::On);
        assert_eq!(Wn3Mode::from_setting(Some("score-only")), Wn3Mode::ScoreOnly);
    }

    #[test]
    fn what_each_mode_allows() {
        assert!(Wn3Mode::On.may_fetch() && Wn3Mode::On.may_blend() && !Wn3Mode::On.must_purge());
        assert!(Wn3Mode::ScoreOnly.may_fetch() && !Wn3Mode::ScoreOnly.may_blend());
        assert!(!Wn3Mode::Off.may_fetch() && !Wn3Mode::Off.may_blend() && Wn3Mode::Off.must_purge());
    }
}
