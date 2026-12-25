//! The recommended request set and what it costs.

use crate::error::ProviderError;
use crate::grid::{GridCell, GridSize};
use crate::meta::RunMeta;
use crate::model::{Column, Model, Stat, Variable};
use crate::query::{EnsembleQuery, TimeStep};
use crate::switch::Wn3Mode;

const FORECAST_DAYS: u8 = 14;
const DAY: i64 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wn3Detail {
    Full,
    /// Without percentiles, if Open-Meteo ever drops them.
    PlainOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum JobKind {
    /// Humidity, cloud layers, visibility and wind direction for days 0 to 5, from the 2 km model.
    UkDetail,
    /// WeatherNext 3, private.
    WeatherNext3,
    /// Three systems to blend with from day 2.
    OtherMeans,
    /// A fourth system, and the only source of UV on this host.
    UvAndFourthModel,
    /// Members, for the chance of rain in 6 hour windows.
    RainMembers,
}

impl JobKind {
    pub const ALL: [Self; 5] =
        [Self::UkDetail, Self::WeatherNext3, Self::OtherMeans, Self::UvAndFourthModel, Self::RainMembers];

    /// Everyone in one of these cells shares one answer. The coarse models gain nothing from finer
    /// cells, and fewer cells cost less.
    pub fn grid(self) -> GridSize {
        match self {
            Self::UkDetail | Self::WeatherNext3 => GridSize::Tenth,
            Self::OtherMeans | Self::UvAndFourthModel | Self::RainMembers => GridSize::Quarter,
        }
    }

    /// Full 14 day runs worth fetching per day. ECMWF's 06 and 18 UTC ensemble runs stop at day 6.
    pub fn runs_per_day(self) -> u32 {
        match self {
            Self::UkDetail => 8,
            Self::WeatherNext3 => 4,
            Self::OtherMeans | Self::UvAndFourthModel | Self::RainMembers => 2,
        }
    }

    /// Whether the newest run is worth paying for, given the run we hold.
    ///
    /// The 2 km model runs hourly, so any run three hours newer will do. The others must land on
    /// their long runs: ECMWF announces an 06 UTC run too, but it adds nothing after day 6.
    pub fn should_fetch(self, newest: &RunMeta, held_run: Option<i64>, now: i64) -> bool {
        let every = DAY / i64::from(self.runs_per_day());
        let right_run = match (self, held_run) {
            (Self::UkDetail, Some(held)) => newest.run_at.saturating_sub(held) >= every,
            (Self::UkDetail, None) => true,
            _ => newest.run_at.rem_euclid(every) == 0,
        };
        right_run && newest.should_fetch(held_run, now)
    }

    /// Poll this model's metadata to know when to run the job. It is the slowest to arrive.
    pub fn watch(self) -> Model {
        match self {
            Self::UkDetail => Model::UkmoUkMean,
            Self::WeatherNext3 => Model::WeatherNext3,
            Self::OtherMeans => Model::EcmwfIfsMean,
            Self::UvAndFourthModel => Model::NcepGefsMean,
            Self::RainMembers => Model::EcmwfIfsMembers,
        }
    }

    pub fn query(self, cells: Vec<GridCell>) -> Result<EnsembleQuery, ProviderError> {
        use Variable as V;
        let hourly = |models: Vec<Model>, columns, days| {
            EnsembleQuery::new(models, columns, cells.clone(), days, TimeStep::Hourly)
        };
        match self {
            Self::UkDetail => hourly(
                vec![Model::UkmoUkMean],
                mains(&[
                    V::RelativeHumidity,
                    V::DewPoint,
                    V::CloudCover,
                    V::CloudCoverLow,
                    V::CloudCoverMid,
                    V::CloudCoverHigh,
                    V::Visibility,
                    V::WindDirection,
                    V::PressureMsl,
                    V::ShortwaveRadiation,
                ]),
                6,
            ),
            Self::WeatherNext3 => wn3_query(cells, Wn3Detail::Full),
            Self::OtherMeans => {
                let mut columns = mains(&[
                    V::Temperature,
                    V::DewPoint,
                    V::Precipitation,
                    V::Snowfall,
                    V::CloudCover,
                    V::WindSpeed,
                    V::WindDirection,
                    V::WindGust,
                    V::PressureMsl,
                    V::ShortwaveRadiation,
                ]);
                columns.push(Column::new(V::Temperature, Stat::Spread));
                columns.push(Column::new(V::WindSpeed, Stat::Spread));
                hourly(
                    vec![Model::EcmwfIfsMean, Model::EcmwfAifsMean, Model::UkmoGlobalMean],
                    columns,
                    FORECAST_DAYS,
                )
            }
            Self::UvAndFourthModel => {
                let mut columns = mains(&[
                    V::UvIndex,
                    V::UvIndexClearSky,
                    V::Temperature,
                    V::DewPoint,
                    V::CloudCover,
                    V::WindSpeed,
                    V::WindDirection,
                    V::WindGust,
                ]);
                columns.push(Column::new(V::Temperature, Stat::Spread));
                columns.push(Column::new(V::WindSpeed, Stat::Spread));
                hourly(vec![Model::NcepGefsMean], columns, FORECAST_DAYS)
            }
            Self::RainMembers => EnsembleQuery::new(
                vec![Model::EcmwfIfsMembers, Model::CmcGepsMembers, Model::UkmoGlobalMembers],
                mains(&[V::Precipitation]),
                cells,
                FORECAST_DAYS,
                TimeStep::SixHourly,
            ),
        }
    }
}

pub(crate) fn wn3_query(cells: Vec<GridCell>, detail: Wn3Detail) -> Result<EnsembleQuery, ProviderError> {
    use Variable as V;
    let mut columns = mains(&[
        V::Temperature,
        V::DewPoint,
        V::Precipitation,
        V::Snowfall,
        V::CloudCover,
        V::WindSpeed,
        V::WindDirection,
        V::PressureMsl,
        V::ShortwaveRadiation,
    ]);
    if detail == Wn3Detail::Full {
        columns.extend(Stat::PERCENTILES.map(|p| Column::new(V::Precipitation, p)));
        columns.extend([Stat::P10, Stat::P90].map(|p| Column::new(V::Temperature, p)));
        columns.extend([Stat::P10, Stat::P90].map(|p| Column::new(V::WindSpeed, p)));
    }
    EnsembleQuery::new(vec![Model::WeatherNext3], columns, cells, FORECAST_DAYS, TimeStep::Hourly)
}

fn mains(variables: &[Variable]) -> Vec<Column> {
    variables.iter().copied().map(Column::main).collect()
}

/// The jobs that keep an active place fresh. With the switch off, WeatherNext 3 is not among them.
pub fn plan(mode: Wn3Mode) -> impl Iterator<Item = JobKind> {
    JobKind::ALL.into_iter().filter(move |kind| *kind != JobKind::WeatherNext3 || mode.may_fetch())
}

/// Billing units one active cell uses in a day.
pub fn daily_cost_per_cell(mode: Wn3Mode) -> Result<f64, ProviderError> {
    // The price does not depend on where the cell is.
    let cell = GridCell::containing(51.5, 0.0, GridSize::Tenth)?;
    plan(mode).map(|kind| Ok(kind.query(vec![cell])?.cost() * f64::from(kind.runs_per_day()))).sum()
}

/// Active cells that fit into `units_per_day`.
pub fn cells_supported(units_per_day: f64, mode: Wn3Mode) -> Result<u32, ProviderError> {
    Ok((units_per_day.max(0.0) / daily_cost_per_cell(mode)?).floor() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell() -> GridCell {
        GridCell::containing(51.4779, -0.0015, GridSize::Tenth).unwrap()
    }

    #[test]
    fn price_list() {
        let price: Vec<(JobKind, f64)> =
            JobKind::ALL.into_iter().map(|k| (k, k.query(vec![cell()]).unwrap().cost())).collect();
        let expected = [
            (JobKind::UkDetail, 1.0),
            (JobKind::WeatherNext3, 1.8),
            (JobKind::OtherMeans, 3.6),
            (JobKind::UvAndFourthModel, 1.0),
            (JobKind::RainMembers, 9.0),
        ];
        for ((k, got), (k2, want)) in price.into_iter().zip(expected) {
            assert_eq!(k, k2);
            assert!((got - want).abs() < 1e-9, "{k:?} {got}");
        }
        assert!((daily_cost_per_cell(Wn3Mode::On).unwrap() - 42.4).abs() < 1e-9);
        assert_eq!(cells_supported(10_000.0, Wn3Mode::On).unwrap(), 235);
        assert_eq!(cells_supported(447.0, Wn3Mode::On).unwrap(), 10);
    }

    #[test]
    fn the_switch_removes_the_request() {
        for mode in [Wn3Mode::On, Wn3Mode::ScoreOnly, Wn3Mode::Off] {
            let asked: Vec<JobKind> = plan(mode).collect();
            assert_eq!(asked.contains(&JobKind::WeatherNext3), mode.may_fetch());
            assert_eq!(asked.len(), if mode.may_fetch() { 5 } else { 4 });
        }
    }

    /// The daily price assumes exactly `runs_per_day` fetches. Replays a week of hourly runs.
    #[test]
    fn a_week_of_polling_costs_what_we_say() {
        for (kind, runs_every) in [
            (JobKind::UkDetail, 3_600),
            (JobKind::WeatherNext3, 21_600),
            (JobKind::OtherMeans, 21_600),
            (JobKind::RainMembers, 21_600),
        ] {
            let start = 1_798_156_800;
            let (mut held, mut fetched) = (None, 0);
            for tick in 0..7 * 48 {
                let now: i64 = start + tick * 1_800;
                let run_at = now - now.rem_euclid(runs_every);
                let meta = RunMeta { run_at, available_at: run_at, update_every_secs: runs_every };
                if kind.should_fetch(&meta, held, now) {
                    held = Some(run_at);
                    fetched += 1;
                }
            }
            assert_eq!(fetched, 7 * kind.runs_per_day(), "{kind:?}");
        }
    }

    /// WeatherNext 3 never shares a request, so stopping it cannot disturb the others.
    #[test]
    fn wn3_travels_alone() {
        for kind in JobKind::ALL {
            let query = kind.query(vec![cell()]).unwrap();
            let has = query.models().contains(&Model::WeatherNext3);
            assert_eq!(has, kind == JobKind::WeatherNext3);
            assert!(!has || query.models().len() == 1);
        }
    }
}
