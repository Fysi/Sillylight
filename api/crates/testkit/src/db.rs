use crate::{State as WorldState, World};
use async_trait::async_trait;
use sl_core::{
    Error, Result, UnixTime,
    ports::{Budgets, Caps, Installs, Moment, Moments, Report, Reports, Spend, State, States},
    time::{DAY, HOUR, MINUTE},
};
use std::{collections::BTreeMap, sync::MutexGuard};

#[derive(Debug, Default)]
pub struct Tables {
    pub states: BTreeMap<String, (String, UnixTime)>,
    pub leases: BTreeMap<String, UnixTime>,
    /// (account, window length, window start) to amount spent.
    pub spent: BTreeMap<(String, i64, i64), f64>,
    pub held: BTreeMap<String, UnixTime>,
    /// Token hash to install id.
    pub installs: BTreeMap<String, String>,
    pub moments: Vec<Moment>,
    pub reports: Vec<Report>,
}

impl World {
    fn open(&self) -> Result<MutexGuard<'_, WorldState>> {
        let state = self.state();
        if state.db_down { Err(Error::Storage("db")) } else { Ok(state) }
    }
}

#[async_trait]
impl States for World {
    async fn state(&self, key: &str) -> Result<Option<State>> {
        Ok(self.states(key).await?.into_iter().find(|s| s.key == key))
    }

    async fn states(&self, prefix: &str) -> Result<Vec<State>> {
        let world = self.open()?;
        let rows = world.db.states.iter().filter(|(k, _)| k.starts_with(prefix));
        Ok(rows.map(|(k, (v, at))| State { key: k.clone(), value: v.clone(), updated_at: *at }).collect())
    }

    async fn set_state(&self, key: &str, value: &str, now: UnixTime) -> Result<()> {
        self.open()?.db.states.insert(key.to_owned(), (value.to_owned(), now));
        Ok(())
    }

    async fn lease(&self, key: &str, secs: u32, now: UnixTime) -> Result<bool> {
        let mut world = self.open()?;
        if world.db.leases.get(key).is_some_and(|until| *until > now) {
            return Ok(false);
        }
        world.db.leases.insert(key.to_owned(), now.plus(i64::from(secs)));
        Ok(true)
    }

    async fn release(&self, key: &str) -> Result<()> {
        self.open()?.db.leases.remove(key);
        Ok(())
    }
}

#[async_trait]
impl Budgets for World {
    async fn spend(&self, account: &str, cost: f64, caps: Caps, now: UnixTime) -> Result<Spend> {
        let mut world = self.open()?;
        if let Some(until) = world.db.held.get(account).filter(|until| **until > now) {
            return Ok(Spend::Refused { retry_at: *until });
        }
        let windows = [(MINUTE, caps.minute), (HOUR, caps.hour), (DAY, caps.day)];
        let keys = windows.map(|(len, cap)| {
            let start = now.0.div_euclid(len) * len;
            ((account.to_owned(), len, start), cap, UnixTime(start + len))
        });
        for (key, cap, ends) in keys.iter().rev() {
            if world.db.spent.get(key).copied().unwrap_or(0.0) + cost > *cap {
                return Ok(Spend::Refused { retry_at: *ends });
            }
        }
        for (key, _, _) in keys {
            *world.db.spent.entry(key).or_default() += cost;
        }
        Ok(Spend::Granted)
    }

    async fn hold(&self, account: &str, until: UnixTime) -> Result<()> {
        let mut world = self.open()?;
        let held = world.db.held.entry(account.to_owned()).or_insert(until);
        *held = (*held).max(until);
        Ok(())
    }

    async fn spent_today(&self, account: &str, now: UnixTime) -> Result<f64> {
        let key = (account.to_owned(), DAY, now.day_floor().0);
        Ok(self.open()?.db.spent.get(&key).copied().unwrap_or(0.0))
    }
}

#[async_trait]
impl Installs for World {
    async fn add_install(&self, id: &str, token_hash: &str, _now: UnixTime) -> Result<()> {
        self.open()?.db.installs.insert(token_hash.to_owned(), id.to_owned());
        Ok(())
    }

    async fn install_by_token(&self, token_hash: &str) -> Result<Option<String>> {
        Ok(self.open()?.db.installs.get(token_hash).cloned())
    }

    async fn delete_install(&self, id: &str) -> Result<()> {
        let mut world = self.open()?;
        world.db.installs.retain(|_, install| install != id);
        world.db.moments.retain(|m| m.install_id != id);
        world.db.reports.retain(|r| r.install_id != id);
        Ok(())
    }
}

#[async_trait]
impl Moments for World {
    async fn add_moment(&self, moment: &Moment) -> Result<()> {
        self.open()?.db.moments.push(moment.clone());
        Ok(())
    }

    async fn moments_of(&self, install_id: &str) -> Result<Vec<Moment>> {
        let world = self.open()?;
        Ok(world.db.moments.iter().rev().filter(|m| m.install_id == install_id).cloned().collect())
    }

    async fn moment(&self, install_id: &str, id: &str) -> Result<Option<Moment>> {
        let world = self.open()?;
        Ok(world.db.moments.iter().find(|m| m.id == id && m.install_id == install_id).cloned())
    }

    async fn delete_moment(&self, install_id: &str, id: &str) -> Result<bool> {
        let mut world = self.open()?;
        let before = world.db.moments.len();
        world.db.moments.retain(|m| !(m.id == id && m.install_id == install_id));
        Ok(world.db.moments.len() < before)
    }

    async fn due_moments(&self, now: UnixTime, limit: u32) -> Result<Vec<Moment>> {
        let world = self.open()?;
        let mut due: Vec<_> = world.db.moments.iter().filter(|m| m.next_check_at <= now).cloned().collect();
        due.sort_by_key(|m| m.next_check_at);
        due.truncate(limit as usize);
        Ok(due)
    }

    async fn save_progress(&self, id: &str, progress: &str, next_check_at: UnixTime) -> Result<()> {
        let mut world = self.open()?;
        for moment in world.db.moments.iter_mut().filter(|m| m.id == id) {
            moment.progress = progress.to_owned();
            moment.next_check_at = next_check_at;
        }
        Ok(())
    }

    async fn forget_moments(&self, before: UnixTime) -> Result<u32> {
        let mut world = self.open()?;
        let count = world.db.moments.len();
        world.db.moments.retain(|m| m.window.to >= before);
        Ok(u32::try_from(count - world.db.moments.len()).unwrap())
    }
}

#[async_trait]
impl Reports for World {
    async fn add_report(&self, report: &Report) -> Result<()> {
        self.open()?.db.reports.push(report.clone());
        Ok(())
    }
}
