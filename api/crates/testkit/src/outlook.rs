use crate::{region::mild_forecast, testland_source};
use async_trait::async_trait;
use sl_core::{
    Between, Cell, Error, Job, NearForecast, Outlook, OutlookPart, OutlookSource, Ports, Probability, Result,
    Source, Sunshine, SunshineHour, UnixTime, Versions, time::HOUR,
};

/// What the outlook credits when it had WeatherNext 3 in it, so that tests can look for it.
pub fn weathernext_source() -> Source {
    Source { id: "weathernext".into(), class: sl_core::LicenceClass::WeatherNext, ..testland_source() }
}

/// Two weeks of mild, mostly dry days and twelve ensemble members, nine of them dry. Nothing is fetched.
#[derive(Default)]
pub struct TestOutlook {
    /// Answers with an error, as when nothing was ever stored and the source is down.
    pub down: bool,
    /// Somebody else is fetching the raw model for the same place.
    pub near_busy: bool,
}

#[async_trait]
impl OutlookSource for TestOutlook {
    async fn outlook(&self, _: &Ports, _: Cell, country: Option<&str>, now: UnixTime) -> Result<Outlook> {
        if self.down {
            return Err(Error::upstream("test", sl_core::Fault::Timeout));
        }
        // "US" stands for a country the licence leaves out, and nobody knows what `None` is.
        let weathernext = country.is_some_and(|c| c != "US");
        let part = |n: i64| {
            let from = now.day_floor().plus(n * 6 * HOUR);
            OutlookPart {
                window: Between::new(from, from.plus(6 * HOUR)),
                low_c: Some(7),
                high_c: Some(11),
                rain: Probability::clamped(0.2).map(Into::into),
                wind_ms: Some(4),
                cloud_pct: Some(40),
                systems: if weathernext { 3 } else { 2 },
                includes_weathernext: weathernext,
            }
        };
        let sunny = |n: i64| SunshineHour { at: now.hour_floor().plus(n * HOUR), shortwave_wm2: 150.0 };
        Ok(Outlook {
            issued_at: now.day_floor(),
            parts: (0..56).map(part).collect(),
            sunshine: Sunshine {
                hours: (0..72).map(sunny).collect(),
                sources: vec![Source { id: "open-sunshine".into(), ..testland_source() }],
            },
            includes_weathernext: weathernext,
            missing: Vec::new(),
            sources: if weathernext {
                vec![testland_source(), weathernext_source()]
            } else {
                vec![testland_source()]
            },
        })
    }

    async fn near(&self, _: &Ports, _: Cell, now: UnixTime) -> Result<NearForecast> {
        if self.down {
            return Err(Error::upstream("test", sl_core::Fault::Timeout));
        }
        if self.near_busy {
            return Err(Error::Busy { retry_after_secs: 3 });
        }
        Ok(NearForecast { calibrated: false, ..mild_forecast(now) })
    }

    async fn versions(&self, _: &Ports, _: Cell, window: Between, now: UnixTime) -> Result<Option<Versions>> {
        if self.down || window.to.since(now) > 14 * 24 * HOUR {
            return Ok(None);
        }
        // Steps start at 00, 06, 12 and 18 UTC, whatever was asked for.
        let six = |t: i64| t.div_euclid(6 * HOUR) * 6 * HOUR;
        let covers = Between::new(UnixTime(six(window.from.0)), UnixTime(six(window.to.0 - 1) + 6 * HOUR));
        let steps = usize::try_from(covers.seconds() / (6 * HOUR)).unwrap();
        let member = |n: usize| vec![Some(if n < 9 { 0.0 } else { 3.0 }); steps];
        Ok(Some(Versions {
            covers,
            issued_at: now.day_floor(),
            step_h: 6,
            members: (0..12).map(member).collect(),
            sources: vec![testland_source()],
        }))
    }

    async fn refresh(&self, _: &Ports, _: Cell, _: UnixTime) -> Result<()> {
        Ok(())
    }

    async fn failures_in_a_row(&self, _: &Ports, _: UnixTime) -> Result<u32> {
        Ok(if self.down { 6 } else { 0 })
    }

    async fn purge_weathernext(&self, _: &Ports) -> Result<()> {
        Ok(())
    }

    async fn plan_jobs(&self, _: &Ports, _: UnixTime) -> Result<Vec<Job>> {
        Ok(Vec::new())
    }
}
