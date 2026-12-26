//! One decoded answer: columns of numbers over regular times. This is also the form it is stored in.
//!
//! A table can hold raw WeatherNext 3 values, so it has no `Debug` and never reaches an error or a log.

use crate::{
    dataset::{Dataset, SIX_HOURS},
    model::{Column, Model},
};
use serde::{Deserialize, Serialize};
use sl_core::{Fault, LatLon, UnixTime, time::DAY};
use std::collections::BTreeMap;

/// A system whose run is this much older than the newest one beside it brings old news, and is left out. Two long
/// runs. Our judgement.
pub(crate) const LATE_SECS: i64 = DAY;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Table {
    /// Where the model's nearest grid point is.
    pub grid_point: LatLon,
    /// Height of the ground at the place we asked for.
    pub altitude_m: Option<f32>,
    /// The run that each model was at, whether or not it sent anything.
    runs: Vec<(Model, UnixTime)>,
    first: UnixTime,
    step_secs: i64,
    series: Vec<Series>,
    /// The only tables that WeatherNext 3 may be blended with, stored in the same row so that no answer can see one
    /// without the other. Empty for everybody else. See `outlook::pair`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub beside: BTreeMap<Dataset, Table>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Series {
    model: Model,
    column: Column,
    values: Vec<Option<f32>>,
}

#[derive(Deserialize)]
struct Answer {
    latitude: f64,
    longitude: f64,
    elevation: Option<f32>,
    hourly_units: BTreeMap<String, String>,
    hourly: BTreeMap<String, Vec<Option<f64>>>,
}

impl Table {
    /// Decodes a body. `runs` says how old each model's data is, because the answer itself does not. A model
    /// without one is left out: nobody could say how old it is.
    pub fn read(
        dataset: Dataset,
        runs: &[(Model, UnixTime)],
        body: &[u8],
        now: UnixTime,
    ) -> Result<Self, Fault> {
        // serde's own message can quote the input, so it is dropped.
        let mut answer: Answer =
            serde_json::from_slice(body).map_err(|_| Fault::Unreadable("not the JSON we know"))?;
        let first = first_time(dataset, &mut answer, now)?;
        let mut series = Vec::new();
        for (name, values) in answer.hourly {
            let (model, column, _) =
                dataset.parse_name(&name).ok_or(Fault::Unreadable("a column nobody asked for"))?;
            if values.len() != dataset.steps() {
                return Err(Fault::Incomplete("a column stops early"));
            }
            // A variable the model lacks comes back as nulls with the unit "undefined". That is not zero.
            if values.iter().all(Option::is_none) || !runs.iter().any(|(known, _)| *known == model) {
                continue;
            }
            if answer.hourly_units.get(&name).map(String::as_str) != Some(column.shape().unit) {
                return Err(Fault::Unreadable("a unit changed"));
            }
            series.push(Series { model, column, values: plausible(column, &values)? });
        }
        if series.is_empty() {
            return Err(Fault::Incomplete("no model sent anything"));
        }
        Ok(Self {
            grid_point: LatLon { lat: answer.latitude, lon: answer.longitude },
            altitude_m: answer.elevation,
            runs: runs.to_vec(),
            first,
            step_secs: dataset.step_secs(),
            series,
            beside: BTreeMap::new(),
        })
    }

    /// The runs behind the numbers in here.
    fn runs_in_use(&self) -> impl Iterator<Item = (Model, UnixTime)> {
        self.runs.iter().filter(|(model, _)| self.series.iter().any(|s| s.model == *model)).copied()
    }

    pub fn newest_run(&self) -> Option<UnixTime> {
        self.runs_in_use().map(|(_, run)| run).max()
    }

    pub fn oldest_run(&self) -> Option<UnixTime> {
        self.runs_in_use().map(|(_, run)| run).min()
    }

    pub fn run_of(&self, model: Model) -> Option<UnixTime> {
        self.runs.iter().find(|(known, _)| *known == model).map(|(_, run)| *run)
    }

    /// The models with numbers in here that are not late.
    pub fn models(&self) -> impl Iterator<Item = Model> {
        let newest = self.newest_run();
        let in_time = move |run: UnixTime| newest.is_some_and(|newest| newest.since(run) <= LATE_SECS);
        self.runs_in_use().filter(move |(_, run)| in_time(*run)).map(|(model, _)| model)
    }

    pub const fn step_secs(&self) -> i64 {
        self.step_secs
    }

    pub const fn first(&self) -> UnixTime {
        self.first
    }

    fn index_of(&self, time: UnixTime) -> Option<usize> {
        let ahead = time.since(self.first);
        let whole = ahead.checked_rem(self.step_secs) == Some(0);
        usize::try_from(ahead.checked_div(self.step_secs)?).ok().filter(|_| whole)
    }

    pub fn value(&self, model: Model, column: Column, time: UnixTime) -> Option<f64> {
        let index = self.index_of(time)?;
        let series = self.series.iter().find(|s| s.model == model && s.column == column)?;
        series.values.get(index).copied().flatten().map(f64::from)
    }

    /// The same column at several times, each `step_secs` after the last. `None` unless all are there.
    pub fn values<const N: usize>(&self, model: Model, column: Column, from: UnixTime) -> Option<[f64; N]> {
        let mut found = [0.0; N];
        let mut at = from;
        for slot in &mut found {
            *slot = self.value(model, column, at)?;
            at = at.plus(self.step_secs);
        }
        Some(found)
    }

    /// The rain of each member at one time, always in the same order.
    pub fn member_rain(&self, model: Model, time: UnixTime) -> Vec<Option<f32>> {
        let Some(index) = self.index_of(time) else { return Vec::new() };
        let of_model = self.series.iter().filter(|s| s.model == model && s.column == Column::Rain);
        of_model.map(|s| s.values.get(index).copied().flatten()).collect()
    }
}

/// Checks that the times are the ones asked for, from midnight UTC today, and returns the first.
fn first_time(dataset: Dataset, answer: &mut Answer, now: UnixTime) -> Result<UnixTime, Fault> {
    if answer.hourly_units.get("time").map(String::as_str) != Some("unixtime") {
        return Err(Fault::Unreadable("times are not unix seconds"));
    }
    let times = answer.hourly.remove("time").ok_or(Fault::Unreadable("no times"))?;
    let first = times.first().copied().flatten().ok_or(Fault::Unreadable("no times"))?;
    // The day it was sent, give or take one if midnight passed on the way.
    let day = now.day_floor();
    let first = [-DAY, 0, DAY]
        .map(|shift| day.plus(shift))
        .into_iter()
        .find(|day| day.0 as f64 == first)
        .ok_or(Fault::Unreadable("not today's forecast"))?;
    let regular = times.iter().zip(0_i64..).all(|(time, n)| {
        let expected = first.plus(n * dataset.step_secs());
        *time == Some(expected.0 as f64)
    });
    if !regular {
        return Err(Fault::Unreadable("uneven times"));
    }
    if times.len() != dataset.steps() {
        return Err(Fault::Incomplete("fewer hours than asked for"));
    }
    Ok(first)
}

fn plausible(column: Column, values: &[Option<f64>]) -> Result<Vec<Option<f32>>, Fault> {
    let (lowest, highest) = column.shape().range;
    if values.iter().flatten().any(|v| !(lowest..=highest).contains(v)) {
        return Err(Fault::Implausible("a value no weather could give"));
    }
    let is_rain = column == Column::Rain || Column::RAIN_PERCENTILES.contains(&column);
    let clean = |v: f64| if is_rain { v.max(0.0) } else { v };
    Ok(values.iter().map(|v| v.map(|v| clean(v) as f32)).collect())
}

/// Start of the six hours, from 00, 06, 12 or 18 UTC, that hold `time`.
pub(crate) const fn six_floor(time: UnixTime) -> UnixTime {
    UnixTime(time.0.div_euclid(SIX_HOURS) * SIX_HOURS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAIN: &[u8] = include_bytes!("../tests/fixtures/rain.json");
    const UK_DETAIL: &[u8] = include_bytes!("../tests/fixtures/uk_detail.json");
    /// 25 December 2026, 12:20 UTC, when they were recorded.
    const NOW: UnixTime = UnixTime(1_798_201_200);

    fn runs(dataset: Dataset) -> Vec<(Model, UnixTime)> {
        dataset.models().iter().map(|model| (*model, NOW.day_floor())).collect()
    }

    fn read(dataset: Dataset, body: &str) -> Result<Table, Fault> {
        Table::read(dataset, &runs(dataset), body.as_bytes(), NOW)
    }

    #[test]
    fn every_member_is_there_and_rain_is_never_negative() {
        let table = Table::read(Dataset::Rain, &runs(Dataset::Rain), RAIN, NOW).unwrap();
        let raw: serde_json::Value = serde_json::from_slice(RAIN).unwrap();
        let hourly = raw["hourly"].as_object().unwrap();
        let mut dips = 0;
        for (model, members) in [(Model::IfsMembers, 51), (Model::AifsMembers, 51), (Model::GefsMembers, 31)]
        {
            let columns: Vec<_> = hourly.iter().filter(|(name, _)| name.ends_with(model.id())).collect();
            assert_eq!(columns.len(), members);
            for step in 0..64_u8 {
                let mut sent: Vec<Option<f32>> = Vec::new();
                for (_, values) in &columns {
                    let mm = values[usize::from(step)].as_f64();
                    dips += usize::from(mm.is_some_and(|mm| mm < 0.0));
                    sent.push(mm.map(|mm| mm.max(0.0) as f32));
                }
                let mut read = table.member_rain(model, table.first().plus(i64::from(step) * SIX_HOURS));
                let order = |a: &Option<f32>, b: &Option<f32>| a.partial_cmp(b).unwrap();
                sent.sort_by(order);
                read.sort_by(order);
                assert_eq!(read, sent, "{model:?} {step}");
            }
        }
        assert!(dips > 0, "the recording should have some negative rain in it");
    }

    #[test]
    fn a_stored_table_comes_back_the_same() {
        for (dataset, body) in [(Dataset::Rain, RAIN), (Dataset::UkDetail, UK_DETAIL)] {
            let table = Table::read(dataset, &runs(dataset), body, NOW).unwrap();
            let stored = serde_json::to_vec(&table).unwrap();
            assert!(serde_json::from_slice::<Table>(&stored).unwrap() == table);
        }
    }

    #[test]
    fn damaged_answers_are_refused_without_quoting_them() {
        let good = String::from_utf8(UK_DETAIL.to_vec()).unwrap();
        assert!(read(Dataset::UkDetail, &good).is_ok());
        let swap = |from: &str, to: &str| {
            let changed = good.replacen(from, to, 1);
            assert_ne!(changed, good, "{from} is not in the recording");
            changed
        };
        let mut impossible: serde_json::Value = serde_json::from_str(&good).unwrap();
        impossible["hourly"]["cloud_cover"][30] = 999.into();
        let half: String = good.chars().take(good.len() / 2).collect();
        use Fault::{Implausible, Incomplete, Unreadable};
        let cases = [
            (String::new(), Unreadable("not the JSON we know")),
            ("[]".into(), Unreadable("not the JSON we know")),
            ("null".into(), Unreadable("not the JSON we know")),
            ("<html>busy</html>".into(), Unreadable("not the JSON we know")),
            ("[".repeat(100_000), Unreadable("not the JSON we know")),
            (half, Unreadable("not the JSON we know")),
            (swap("\"%\"", "\"fraction\""), Unreadable("a unit changed")),
            (swap("unixtime", "iso8601"), Unreadable("times are not unix seconds")),
            (swap("\"cloud_cover\":[", "\"surprise\":["), Unreadable("a column nobody asked for")),
            (swap("1798156800,", ""), Unreadable("not today's forecast")),
            (swap("1798160400,", "1798160401,"), Unreadable("uneven times")),
            (swap("1798160400,", "null,"), Unreadable("uneven times")),
            (swap(",1798671600]", "]"), Incomplete("fewer hours than asked for")),
            (swap("\"cloud_cover\":[", "\"cloud_cover\":[1,"), Incomplete("a column stops early")),
            (impossible.to_string(), Implausible("a value no weather could give")),
        ];
        for (n, (body, fault)) in cases.into_iter().enumerate() {
            assert_eq!(read(Dataset::UkDetail, &body).err(), Some(fault), "case {n}");
        }
        let late = Table::read(Dataset::UkDetail, &runs(Dataset::UkDetail), UK_DETAIL, NOW.plus(2 * DAY));
        assert_eq!(late.err(), Some(Unreadable("not today's forecast")));
    }

    /// A recording from near Edinburgh has -0.6 mm. A little more must not cost everybody the rain, and a number that
    /// stands for "missing" must not pass as dry.
    #[test]
    fn rain_a_little_below_zero_is_dry_and_far_below_is_an_error() {
        let with = |mm: f64| {
            let mut answer: serde_json::Value = serde_json::from_slice(RAIN).unwrap();
            answer["hourly"]["precipitation_ecmwf_ifs025_ensemble"][50] = mm.into();
            read(Dataset::Rain, &answer.to_string())
        };
        for mm in [-0.6, -1.2, -3.0] {
            let table = with(mm).ok().unwrap();
            assert_eq!(
                table.value(Model::IfsMembers, Column::Rain, table.first().plus(50 * SIX_HOURS)),
                Some(0.0)
            );
        }
        for mm in [-99.0, -999.0, -9999.0] {
            assert_eq!(with(mm).err(), Some(Fault::Implausible("a value no weather could give")));
        }
    }

    #[test]
    fn a_model_whose_age_nobody_knows_is_left_out() {
        let known = [(Model::GefsMembers, NOW.day_floor())];
        let table = Table::read(Dataset::Rain, &known, RAIN, NOW).unwrap();
        assert_eq!(table.models().collect::<Vec<_>>(), [Model::GefsMembers]);
        assert!(table.member_rain(Model::IfsMembers, table.first()).is_empty());
        assert_eq!(
            Table::read(Dataset::Rain, &[], RAIN, NOW).err(),
            Some(Fault::Incomplete("no model sent anything"))
        );
    }

    #[test]
    fn a_missing_variable_is_missing_and_not_zero() {
        // How the service answers for a variable that a model lacks, as seen for `precipitation_probability`.
        let mut answer: serde_json::Value = serde_json::from_slice(UK_DETAIL).unwrap();
        answer["hourly_units"]["visibility"] = "undefined".into();
        answer["hourly"]["visibility"] = vec![serde_json::Value::Null; 144].into();
        let table = read(Dataset::UkDetail, &answer.to_string()).unwrap();
        assert_eq!(table.value(Model::UkMean, Column::Visibility, NOW.hour_floor()), None);
        assert!(table.value(Model::UkMean, Column::Cloud, NOW.hour_floor()).is_some());
    }

    #[test]
    fn times_between_or_outside_the_steps_have_no_value() {
        let table = Table::read(Dataset::UkDetail, &runs(Dataset::UkDetail), UK_DETAIL, NOW).unwrap();
        let at = |time: UnixTime| table.value(Model::UkMean, Column::Pressure, time);
        assert!(at(table.first()).is_some());
        for time in [NOW, table.first().plus(-3600), table.first().plus(7 * DAY), UnixTime(i64::MIN)] {
            assert_eq!(at(time), None);
        }
    }
}
