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
    /// Token hash to install id and when it was made.
    pub installs: BTreeMap<String, (String, UnixTime)>,
    pub moments: Vec<Moment>,
    pub reports: Vec<Report>,
}

impl Tables {
    /// What a foreign key does in the real database.
    fn needs_install(&self, id: &str) -> Result<()> {
        if self.installs.values().any(|(known, _)| known == id) { Ok(()) } else { Err(Error::NotFound) }
    }
}

fn shrunk(before: usize, after: usize) -> u32 {
    u32::try_from(before - after).unwrap()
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

    async fn forget_states(&self, prefix: &str, before: UnixTime) -> Result<u32> {
        let states = &mut self.open()?.db.states;
        let count = states.len();
        states.retain(|key, (_, at)| !key.starts_with(prefix) || *at >= before);
        Ok(shrunk(count, states.len()))
    }

    async fn forget_leases(&self, before: UnixTime) -> Result<u32> {
        let leases = &mut self.open()?.db.leases;
        let count = leases.len();
        leases.retain(|_, until| *until >= before);
        Ok(shrunk(count, leases.len()))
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

    async fn forget_spent(&self, before: UnixTime) -> Result<u32> {
        let db = &mut self.open()?.db;
        let count = db.spent.len() + db.held.len();
        db.spent.retain(|(_, len, start), _| start + len >= before.0);
        db.held.retain(|_, until| *until >= before);
        Ok(shrunk(count, db.spent.len() + db.held.len()))
    }
}

#[async_trait]
impl Installs for World {
    async fn add_install(&self, id: &str, token_hash: &str, now: UnixTime) -> Result<()> {
        self.open()?.db.installs.insert(token_hash.to_owned(), (id.to_owned(), now));
        Ok(())
    }

    async fn install_by_token(&self, token_hash: &str) -> Result<Option<String>> {
        Ok(self.open()?.db.installs.get(token_hash).map(|(id, _)| id.clone()))
    }

    async fn delete_install(&self, id: &str) -> Result<()> {
        let mut world = self.open()?;
        world.db.installs.retain(|_, (install, _)| install != id);
        world.db.moments.retain(|m| m.install_id != id);
        world.db.reports.retain(|r| r.install_id != id);
        Ok(())
    }

    async fn forget_idle_installs(&self, made_before: UnixTime) -> Result<u32> {
        let db = &mut self.open()?.db;
        let count = db.installs.len();
        let busy = |id: &String| {
            db.moments.iter().any(|m| m.install_id == *id) || db.reports.iter().any(|r| r.install_id == *id)
        };
        db.installs.retain(|_, (id, made)| *made >= made_before || busy(id));
        Ok(shrunk(count, db.installs.len()))
    }
}

#[async_trait]
impl Moments for World {
    async fn add_moment(&self, moment: &Moment, limit: u32) -> Result<bool> {
        let db = &mut self.open()?.db;
        db.needs_install(&moment.install_id)?;
        let mine = || db.moments.iter().filter(|m| m.install_id == moment.install_id);
        let same = |m: &Moment| (m.cell, m.window, m.kind) == (moment.cell, moment.window, moment.kind);
        if mine().count() >= limit as usize || mine().any(same) {
            return Ok(false);
        }
        db.moments.push(moment.clone());
        Ok(true)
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

    async fn any_moment_due(&self, now: UnixTime) -> Result<bool> {
        Ok(self.open()?.db.moments.iter().any(|m| m.next_check_at <= now))
    }

    async fn claim_moment(&self, now: UnixTime, again_at: UnixTime) -> Result<Option<Moment>> {
        let mut world = self.open()?;
        let due = world.db.moments.iter_mut().filter(|m| m.next_check_at <= now);
        Ok(due.min_by_key(|m| m.next_check_at).map(|moment| {
            moment.next_check_at = again_at;
            moment.clone()
        }))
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
        let moments = &mut self.open()?.db.moments;
        let count = moments.len();
        moments.retain(|m| m.window.to >= before);
        Ok(shrunk(count, moments.len()))
    }
}

#[async_trait]
impl Reports for World {
    async fn add_report(&self, report: &Report, limit: u32, since: UnixTime) -> Result<bool> {
        let db = &mut self.open()?.db;
        db.needs_install(&report.install_id)?;
        let recent =
            db.reports.iter().filter(|r| r.install_id == report.install_id && r.made_at > since).count();
        if recent >= limit as usize {
            return Ok(false);
        }
        db.reports.push(report.clone());
        Ok(true)
    }

    async fn forget_reports(&self, before: UnixTime) -> Result<u32> {
        let reports = &mut self.open()?.db.reports;
        let count = reports.len();
        reports.retain(|r| r.made_at >= before);
        Ok(shrunk(count, reports.len()))
    }
}
