use crate::testland_source;
use async_trait::async_trait;
use sl_core::{
    Between, Cell, Error, Outlook, OutlookPart, OutlookSource, Ports, Probability, Result, SunshineHour,
    UnixTime, Versions, time::HOUR,
};

/// Two weeks of mild, mostly dry days and twelve ensemble members, nine of them dry. Nothing is fetched.
pub struct TestOutlook {
    /// Answers with an error, as when nothing was ever stored and the source is down.
    pub down: bool,
}

#[async_trait]
impl OutlookSource for TestOutlook {
    async fn outlook(&self, _: &Ports, _: Cell, country: Option<&str>, now: UnixTime) -> Result<Outlook> {
        if self.down {
            return Err(Error::upstream("test", sl_core::Fault::Timeout));
        }
        // "US" stands for a country the licence leaves out.
        let weathernext = country != Some("US");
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
            sunshine: (0..72).map(sunny).collect(),
            includes_weathernext: weathernext,
            missing: Vec::new(),
            sources: vec![testland_source()],
        })
    }

    async fn versions(&self, _: &Ports, _: Cell, window: Between, now: UnixTime) -> Result<Option<Versions>> {
        if self.down || window.to.since(now) > 14 * 24 * HOUR {
            return Ok(None);
        }
        let steps = usize::try_from(window.seconds() / (6 * HOUR)).unwrap().max(1);
        let member = |n: usize| vec![Some(if n < 9 { 0.0 } else { 3.0 }); steps];
        Ok(Some(Versions {
            window,
            issued_at: now.day_floor(),
            step_h: 6,
            members: (0..12).map(member).collect(),
            sources: vec![testland_source()],
        }))
    }

    async fn refresh(&self, _: &Ports, _: Cell, _: UnixTime) -> Result<()> {
        Ok(())
    }

    async fn purge_weathernext(&self, _: &Ports) -> Result<()> {
        Ok(())
    }
}
