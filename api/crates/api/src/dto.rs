//! Pieces that several responses share.

use crate::{App, problem::Problem};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use sl_core::{
    Between, Cell, Chance, Error, Line, Mood, Phrasebook, Region, Result, Say, Spread, UnixTime,
    say::{Context, speak},
};
use sl_engine::Scene;
use utoipa::{IntoParams, ToSchema};

/// A UTC time: `2026-12-25T09:30:00Z`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, ToSchema)]
#[schema(value_type = String, format = DateTime, example = "2026-12-25T09:30:00Z")]
pub struct Utc(pub UnixTime);

impl Serialize for Utc {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0.rfc3339())
    }
}

impl<'de> Deserialize<'de> for Utc {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        let bad = || de::Error::custom("times look like 2026-12-25T09:30:00Z");
        let time = UnixTime::parse(&text).map_err(|_| bad())?;
        // The parser also takes the providers' spellings. Callers get one.
        if time.rfc3339() == text { Ok(Self(time)) } else { Err(bad()) }
    }
}

impl From<UnixTime> for Utc {
    fn from(t: UnixTime) -> Self {
        Self(t)
    }
}

/// From `from` up to `to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Window {
    pub from: Utc,
    pub to: Utc,
}

impl From<Between> for Window {
    fn from(b: Between) -> Self {
        Self { from: Utc(b.from), to: Utc(b.to) }
    }
}

impl From<Window> for Between {
    fn from(w: Window) -> Self {
        Self::new(w.from.0, w.to.0)
    }
}

/// A place rounded to 0.01 degrees. More decimals are refused, so exact positions cannot arrive by accident.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CellPoint {
    /// Degrees north.
    #[schema(minimum = -90, maximum = 90, example = 51.48)]
    pub lat: f64,
    /// Degrees east. Negative is west.
    #[schema(minimum = -180, maximum = 180, example = 0.0)]
    pub lon: f64,
}

impl From<Cell> for CellPoint {
    fn from(cell: Cell) -> Self {
        let centre = cell.centre();
        Self { lat: centre.lat, lon: centre.lon }
    }
}

impl TryFrom<CellPoint> for Cell {
    type Error = Error;

    fn try_from(p: CellPoint) -> Result<Self> {
        Self::parse(&p.lat.to_string(), &p.lon.to_string())
    }
}

/// Which place, in which words.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct Here {
    /// Degrees north, at most 2 decimals.
    #[param(value_type = f64, minimum = -90, maximum = 90, example = 51.48)]
    pub lat: String,
    /// Degrees east, at most 2 decimals.
    #[param(value_type = f64, minimum = -180, maximum = 180, example = 0.0)]
    pub lon: String,
    /// `plain` turns the jokes off.
    #[serde(default)]
    #[param(inline)]
    pub voice: Voice,
    /// Language for sentences, such as `en-GB`. Defaults to the region's own.
    #[param(example = "en-GB")]
    pub locale: Option<String>,
}

/// How the sentences may sound.
///
/// - `witty`: jokes where they fit. A hazard never has one. This is the default.
/// - `plain`: no jokes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Voice {
    #[default]
    Witty,
    Plain,
}

/// A request worked out as far as every handler needs it.
pub(crate) struct Asked<'a> {
    pub region: &'a dyn Region,
    pub cell: Cell,
    pub now: UnixTime,
    pub plain: bool,
    book: &'a dyn Phrasebook,
}

impl Here {
    pub(crate) fn resolve<'a>(&self, app: &'a App) -> Result<Asked<'a>, Problem> {
        let cell = Cell::parse(&self.lat, &self.lon)?;
        Ok(Asked::new(app, cell, self.voice, self.locale.as_deref())?)
    }
}

impl<'a> Asked<'a> {
    pub fn new(app: &'a App, cell: Cell, voice: Voice, locale: Option<&str>) -> Result<Self> {
        let region = app.region_at(cell)?;
        let book = app.book(locale, region)?;
        Ok(Self { region, cell, now: app.now(), plain: voice == Voice::Plain, book })
    }

    /// IANA name, for clients to show local times.
    pub fn time_zone(&self) -> String {
        self.region.info().time_zone.to_owned()
    }

    pub fn scene(&self) -> Scene<'a> {
        crate::app::scene(self.region, self.cell, self.now)
    }

    pub fn speaker(&self, mood: Mood) -> Speaker<'a> {
        let salt = self.cell.key().bytes().fold(0_u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into()));
        Speaker { book: self.book, context: Context { now: self.now, clock: self.region, mood, salt } }
    }
}

/// Turns facts into sentences in one voice for a whole response.
pub(crate) struct Speaker<'a> {
    book: &'a dyn Phrasebook,
    context: Context<'a>,
}

impl Speaker<'_> {
    pub fn line(&self, say: &Say) -> Option<Sentence> {
        speak(self.book, say, &self.context).map(Sentence::from)
    }

    pub fn lines(&self, says: &[Say]) -> Vec<Sentence> {
        says.iter().filter_map(|say| self.line(say)).collect()
    }

    pub fn mood(&self) -> Mood {
        self.context.mood
    }
}

/// A sentence ready to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Sentence {
    pub text: String,
    /// The same fact without the joke. Equal to `text` when there is none.
    pub plain: String,
}

impl From<Line> for Sentence {
    fn from(line: Line) -> Self {
        Self { text: line.text, plain: line.plain }
    }
}

/// How sure the source is of a number: half the time it lands between `p25` and `p75`, and four times in five
/// between `p10` and `p90`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, ToSchema)]
pub struct Range {
    /// One time in ten it is lower than this.
    pub p10: f64,
    /// One time in four it is lower than this.
    pub p25: f64,
    /// As likely to be higher as lower. The one to show when there is room for one number.
    pub p50: f64,
    /// One time in four it is higher than this.
    pub p75: f64,
    /// One time in ten it is higher than this.
    pub p90: f64,
}

impl Range {
    /// `scale` turns the source's unit into the published one, and `step` is the finest step to publish.
    pub(crate) fn of(s: &Spread, scale: f64, step: f64) -> Self {
        let r = |v: f32| round(f64::from(v) * scale, step);
        Self { p10: r(s.p10), p25: r(s.p25), p50: r(s.p50), p75: r(s.p75), p90: r(s.p90) }
    }
}

/// Rounds to a multiple of `step`, then drops the binary noise that would show in JSON.
pub(crate) fn round(v: f64, step: f64) -> f64 {
    let stepped = (v / step).round() * step;
    let clean = (stepped * 1000.0).round() / 1000.0;
    // Never "-0".
    clean + 0.0
}

pub(crate) fn pct(chance: impl Into<Chance>) -> u8 {
    chance.into().percent()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_have_one_spelling() {
        let read = |s: &str| serde_json::from_value::<Utc>(serde_json::Value::from(s)).ok();
        assert_eq!(read("2026-12-25T09:30:00Z"), Some(Utc(UnixTime(1_798_191_000))));
        for bad in
            ["20261225T0930Z", "2026-12-25T09:30Z", "2026-12-25 09:30:00Z", "2026-12-25T09:30:00+00:00", ""]
        {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn every_cell_centre_survives_json() {
        for e2 in -18_000_i32..=18_000 {
            let key =
                format!("51.48,{}{}.{:02}", if e2 < 0 { "-" } else { "" }, e2.abs() / 100, e2.abs() % 100);
            let cell = Cell::from_key(&key).unwrap();
            let json = serde_json::to_string(&CellPoint::from(cell)).unwrap();
            let back: CellPoint = serde_json::from_str(&json).unwrap();
            assert_eq!(Cell::try_from(back).unwrap(), cell, "{key}");
        }
    }

    #[test]
    fn exact_positions_in_a_body_are_refused() {
        assert!(Cell::try_from(CellPoint { lat: 51.4779, lon: 0.0 }).is_err());
        assert!(Cell::try_from(CellPoint { lat: f64::NAN, lon: 0.0 }).is_err());
    }

    #[test]
    fn rounding_leaves_no_noise() {
        assert_eq!(
            serde_json::to_string(&[round(0.30000001, 0.1), round(-0.04, 0.1), round(7.24, 0.5)]).unwrap(),
            "[0.3,0.0,7.0]"
        );
    }
}
