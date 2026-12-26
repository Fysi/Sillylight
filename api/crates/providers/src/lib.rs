//! The two-week outlook, from four forecasting systems by way of Open-Meteo.
//!
//! - [`OpenMeteo`] implements [`OutlookSource`]: serve what is stored, fetch when nothing is.
//! - `dataset` has the requests, their price and their timing. Start there to change what is fetched.
//! - `blend` has the rules for Google WeatherNext 3, and is the only place where it meets another number.
//!
//! What must stay true of WeatherNext 3: its raw values are only ever in the private rows of `store`. No type that
//! can hold one has a `Debug` form, and no blend is stored.

mod blend;
mod credits;
mod dataset;
mod model;
mod near;
mod odds;
mod outlook;
mod store;
mod table;
mod terms;
mod upstream;
mod versions;
mod wind;

use async_trait::async_trait;
use dataset::{Dataset, Product};
use futures_util::future::join_all;
use model::Model;
use sl_core::{
    Between, Cell, Error, Fault, Job, NearForecast, Outlook, OutlookSource, Ports, Result, UnixTime,
    Versions, ports::Caps, time::DAY,
};
use store::Held;
use upstream::{Endpoint, PROVIDER, Upstream};

/// One request does the fetching for a place, and this is how long it may take. It is kept once anything was bought,
/// because other places in the world see the stored answer up to a minute later.
const FETCH_LEASE_SECS: u32 = 90;
/// When to try again if somebody else is fetching. They normally take a second or two.
const BUSY_SECS: u32 = 3;
/// At most one refresh is queued for a place in this time.
const QUEUE_LEASE_SECS: u32 = 1800;
/// How long our own rows about failures and refreshes are of use.
const KEEP_ROWS_SECS: i64 = 2 * DAY;

/// How to reach Open-Meteo. It has no `Debug`, because of the key.
#[derive(Default)]
pub struct Settings {
    /// Name of the commercial host. Without one the free service is used, which is for non-commercial use.
    pub host: Option<String>,
    /// Goes with the host.
    pub key: Option<String>,
    /// Off means that WeatherNext 3 is neither fetched nor used nor credited, and that what is stored gets deleted.
    pub weathernext: bool,
}

pub struct OpenMeteo {
    /// Wrong settings are an error for whoever wants to fetch, and leave the rest of the service alone.
    endpoint: Result<Endpoint>,
    weathernext: bool,
}

impl OpenMeteo {
    pub fn new(settings: Settings) -> Self {
        Self { endpoint: Endpoint::new(settings.host, settings.key), weathernext: settings.weathernext }
    }

    fn upstream<'a>(&'a self, ports: &'a Ports, now: UnixTime) -> Result<Upstream<'a>> {
        let endpoint = self.endpoint.as_ref().map_err(Clone::clone)?;
        Ok(Upstream { ports, endpoint, now })
    }

    /// What is stored for a place, fetched first if there is nothing to answer with.
    async fn stored_or_fetched(
        &self,
        ports: &Ports,
        product: Product,
        place: Cell,
        now: UnixTime,
    ) -> Result<Held> {
        let held = store::read_all(ports, product, place, self.weathernext).await?;
        if can_answer(product, &held) {
            if product.wanted(self.weathernext).any(|d| d.is_due(held.get(&d), now)) {
                queue_refresh(ports, product, place, now).await;
            }
            return Ok(held);
        }
        let Update { held, failure, .. } = self.update(ports, product, place, held, now).await?;
        match failure {
            Some(failure) if !can_answer(product, &held) => Err(failure),
            _ => Ok(held),
        }
    }

    /// Fetches what is due for a place, unless somebody else is at it.
    async fn update(
        &self,
        ports: &Ports,
        product: Product,
        place: Cell,
        held: Held,
        now: UnixTime,
    ) -> Result<Update> {
        self.upstream(ports, now)?.has_room_for(0.0).await?;
        let lease = format!("outlook.fetch.{}.{}", product.name(), place.key());
        if !ports.db.lease(&lease, FETCH_LEASE_SECS, now).await? {
            return Err(Error::Busy { retry_after_secs: BUSY_SECS });
        }
        let outcome = self.fetch_due(ports, product, place, held, now).await;
        if !matches!(outcome, Ok(Update { bought: true, .. })) {
            // Somebody else may try, as far as the pauses allow.
            ports.db.release(&lease).await?;
        }
        outcome
    }

    async fn fetch_due(
        &self,
        ports: &Ports,
        product: Product,
        place: Cell,
        mut held: Held,
        now: UnixTime,
    ) -> Result<Update> {
        let upstream = self.upstream(ports, now)?;
        let due = product.wanted(self.weathernext).filter(|d| d.is_due(held.get(d), now));
        let mut failures = Vec::new();

        // First what costs nothing: is there a newer run, and may we ask at all?
        let mut worth = Vec::new();
        let looks = join_all(due.clone().map(|dataset| upstream.look(dataset))).await;
        for (dataset, look) in due.zip(looks) {
            match look {
                Ok(runs) if dataset.is_worth_fetching(held.get(&dataset), &runs, now) => {
                    worth.push((dataset, runs))
                }
                Ok(_) => {}
                Err(failure) => failures.push(failure),
            }
        }
        if !can_answer(product, &held) {
            if worth.iter().any(|(dataset, _)| product.can_answer_with(*dataset)) {
                admit(&upstream, product, &worth).await?;
            } else {
                // The rest alone could not be shown.
                worth.clear();
            }
        }

        let mut bought = Vec::new();
        let answers = join_all(worth.iter().map(|(d, runs)| upstream.fetch(*d, place, runs))).await;
        for ((dataset, _), answer) in worth.iter().zip(answers) {
            match answer {
                Ok(table) => {
                    held.insert(*dataset, table);
                    bought.push(*dataset);
                }
                Err(failure) => failures.push(failure),
            }
        }
        if (outlook::pair(&mut held) || bought.contains(&Dataset::WeatherNext))
            && let Some(weathernext) = held.get(&Dataset::WeatherNext)
            && !upstream.keep(Dataset::WeatherNext, place, weathernext).await
        {
            // The next answer would blend this run of it with other tables.
            held.remove(&Dataset::WeatherNext);
        }
        for failure in &failures {
            ports.telemetry.fault("outlook.fetch", failure);
        }
        Ok(Update { held, failure: failures.into_iter().next(), bought: !bought.is_empty() })
    }
}

/// What an attempt to fetch leaves behind.
struct Update {
    held: Held,
    /// The first thing that went wrong.
    failure: Option<Error>,
    /// Whether anything new is in `held`.
    bought: bool,
}

/// Counts a new place, unless there is no room for what it needs: somebody who cannot be served anyway must not use
/// up a place.
async fn admit(
    upstream: &Upstream<'_>,
    product: Product,
    worth: &[(Dataset, Vec<(Model, UnixTime)>)],
) -> Result<()> {
    upstream.has_room_for(worth.iter().map(|(dataset, _)| dataset.units()).sum()).await?;
    let caps = Caps::daily(product.new_places_a_day());
    upstream.spend(&format!("{PROVIDER}.new.{}", product.name()), 1.0, caps, "new places").await
}

fn can_answer(product: Product, held: &Held) -> bool {
    held.keys().any(|dataset| product.can_answer_with(*dataset))
}

#[async_trait]
impl OutlookSource for OpenMeteo {
    async fn outlook(
        &self,
        ports: &Ports,
        cell: Cell,
        country: Option<&str>,
        now: UnixTime,
    ) -> Result<Outlook> {
        let held = self.stored_or_fetched(ports, Product::Outlook, Product::Outlook.place(cell), now).await?;
        let may_use_weathernext = self.weathernext && terms::allow_weathernext(country);
        outlook::compose(&held, may_use_weathernext, now).ok_or(NOTHING_AHEAD)
    }

    async fn near(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Result<NearForecast> {
        let held = self.stored_or_fetched(ports, Product::Near, Product::Near.place(cell), now).await?;
        near::compose(&held, cell, now).ok_or(NOTHING_AHEAD)
    }

    async fn versions(
        &self,
        ports: &Ports,
        cell: Cell,
        window: Between,
        now: UnixTime,
    ) -> Result<Option<Versions>> {
        if window.to <= now || window.from >= now.plus(versions::REACH_SECS) {
            return Ok(None);
        }
        let place = Product::Outlook.place(cell);
        let rain = store::read(ports, Dataset::Rain, place).await?;
        if Dataset::Rain.is_due(rain.as_ref(), now) {
            queue_refresh(ports, Product::Outlook, place, now).await;
        }
        Ok(rain.and_then(|rain| versions::compose(&rain, window, now)))
    }

    /// A message only names a cell, so rows say which of the two products was meant.
    async fn refresh(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Result<()> {
        let mut outcome = Ok(());
        let near = Product::Near.place(cell);
        let near_was_meant = ports.db.state(&queued_key(Product::Near, near)).await?.is_some();
        if near_was_meant {
            let held = store::read_all(ports, Product::Near, near, self.weathernext).await?;
            // Once the stored copy is gone, nobody is looking any more. The next one who does fetches a new one.
            if can_answer(Product::Near, &held) {
                outcome = refreshed(self.update(ports, Product::Near, near, held, now).await);
            }
        }
        let place = Product::Outlook.place(cell);
        let outlook_was_meant = ports.db.state(&queued_key(Product::Outlook, place)).await?.is_some();
        if outlook_was_meant || !near_was_meant {
            let held = store::read_all(ports, Product::Outlook, place, self.weathernext).await?;
            outcome = outcome.and(refreshed(self.update(ports, Product::Outlook, place, held, now).await));
        }
        outcome
    }

    async fn failures_in_a_row(&self, ports: &Ports, now: UnixTime) -> Result<u32> {
        upstream::most_strikes(ports, now).await
    }

    async fn purge_weathernext(&self, ports: &Ports) -> Result<()> {
        store::purge_weathernext(ports).await
    }

    async fn plan_jobs(&self, ports: &Ports, now: UnixTime) -> Result<Vec<Job>> {
        if let Err(error) = ports.db.forget_states("outlook.", now.plus(-KEEP_ROWS_SECS)).await {
            ports.telemetry.fault("outlook.tidy", &error);
        }
        let must_purge = !self.weathernext && store::has_weathernext(ports).await?;
        Ok(if must_purge { vec![Job::PurgeWeatherNext] } else { Vec::new() })
    }
}

/// What is stored has run out, which takes a provider that has been stuck for days.
const NOTHING_AHEAD: Error = Error::upstream(PROVIDER, Fault::Incomplete("nothing for the time ahead"));

/// `Busy` stays an error, so that the queue brings the job back: whoever is fetching may not get everything. A job that
/// would wait longer than it keeps the next one from being queued is over, or they would pile up.
fn refreshed(outcome: Result<Update>) -> Result<()> {
    match outcome.and_then(|update| update.failure.map_or(Ok(()), Err)) {
        Err(
            Error::OverBudget { retry_after_secs, .. }
            | Error::Upstream { fault: Fault::Limited { retry_after_secs: Some(retry_after_secs) }, .. },
        ) if retry_after_secs >= QUEUE_LEASE_SECS => Ok(()),
        outcome => outcome,
    }
}

fn queued_key(product: Product, place: Cell) -> String {
    format!("outlook.queued.{}.{}", product.name(), place.key())
}

/// Never fails the caller, who has a stored answer or can do without.
async fn queue_refresh(ports: &Ports, product: Product, place: Cell, now: UnixTime) {
    if let Err(error) = try_queue_refresh(ports, product, place, now).await {
        ports.telemetry.fault("outlook.queue", &error);
    }
}

async fn try_queue_refresh(ports: &Ports, product: Product, place: Cell, now: UnixTime) -> Result<()> {
    let key = queued_key(product, place);
    if !ports.db.lease(&key, QUEUE_LEASE_SECS, now).await? {
        return Ok(());
    }
    let queued = match ports.db.set_state(&key, "", now).await {
        Ok(()) => ports.queue.send(&[Job::RefreshOutlook { cell: place }]).await,
        failed => failed,
    };
    if queued.is_err() {
        ports.db.release(&key).await?;
    }
    queued
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Debug;

    /// Compiles only while `T` has no `Debug`. With one, both impls below fit and the compiler cannot choose.
    trait HasNoDebug<Choice> {
        fn check() {}
    }
    impl<T: ?Sized> HasNoDebug<()> for T {}
    impl<T: ?Sized + Debug> HasNoDebug<u8> for T {}

    /// These can hold a raw WeatherNext 3 value, or the key.
    #[test]
    fn what_must_stay_private_cannot_be_printed() {
        <table::Table as HasNoDebug<_>>::check();
        <blend::Voice as HasNoDebug<_>>::check();
        <blend::Blended as HasNoDebug<_>>::check();
        <odds::RainPercentiles as HasNoDebug<_>>::check();
        <Settings as HasNoDebug<_>>::check();
        <OpenMeteo as HasNoDebug<_>>::check();
    }
}
