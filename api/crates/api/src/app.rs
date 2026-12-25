use sl_core::{
    Cell, Error, LocalClock, OutlookSource, Phrasebook, Ports, Region, Result, UnixTime,
    ports::{Caps, Spend},
};
use sl_engine::Scene;
use std::{ops::Deref, sync::Arc};

/// Everything the application is made of. The Worker and the tests each build one.
pub struct Parts {
    pub ports: Ports,
    /// The first that covers a place wins.
    pub regions: Vec<Box<dyn Region>>,
    pub books: Vec<Box<dyn Phrasebook>>,
    pub outlook: Box<dyn OutlookSource>,
    pub limits: Limits,
}

/// Limits on what one install or one day may cost us.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub moments_per_install: usize,
    pub reports_per_install_per_day: u32,
    /// These two are shared by everybody.
    pub patches_per_day: f64,
    pub installs_per_day: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            moments_per_install: 20,
            reports_per_install_per_day: 20,
            patches_per_day: 2_000.0,
            installs_per_day: 5_000.0,
        }
    }
}

#[derive(Clone)]
pub struct App(Arc<Parts>);

impl App {
    pub fn new(parts: Parts) -> Self {
        Self(Arc::new(parts))
    }

    pub fn now(&self) -> UnixTime {
        self.ports.clock.now()
    }

    /// The region that covers `cell`. Nothing upstream is asked about a place outside every region.
    pub fn region_at(&self, cell: Cell) -> Result<&dyn Region> {
        let found = self.regions.iter().find(|r| r.covers(cell));
        found.map(AsRef::as_ref).ok_or(Error::NotCovered)
    }

    pub fn region(&self, id: &str) -> Result<&dyn Region> {
        self.regions.iter().find(|r| r.info().id == id).map(AsRef::as_ref).ok_or(Error::NotFound)
    }

    /// The words for `locale`, or for the region's own locale when none is asked for.
    pub fn book(&self, locale: Option<&str>, region: &dyn Region) -> Result<&dyn Phrasebook> {
        let wanted = locale.unwrap_or(region.info().default_locale);
        let found = self.books.iter().find(|b| b.locale().eq_ignore_ascii_case(wanted));
        found.map(AsRef::as_ref).ok_or(Error::InvalidInput("no words for that locale"))
    }
}

/// Takes one from a shared daily allowance, or says when to come back.
pub(crate) async fn spend(app: &App, account: &'static str, per_day: f64) -> Result<()> {
    let now = app.now();
    match app.ports.db.spend(account, 1.0, Caps::daily(per_day), now).await? {
        Spend::Granted => Ok(()),
        Spend::Refused { retry_at } => {
            let retry_after_secs = u32::try_from(retry_at.since(now)).unwrap_or(1).max(1);
            Err(Error::OverBudget { what: account, retry_after_secs })
        }
    }
}

impl Deref for App {
    type Target = Parts;

    fn deref(&self) -> &Parts {
        &self.0
    }
}

pub(crate) fn scene<'a>(region: &'a dyn Region, cell: Cell, now: UnixTime) -> Scene<'a> {
    let clock: &'a dyn LocalClock = region;
    Scene { cell, now, clock }
}
