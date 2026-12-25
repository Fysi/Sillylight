//! The Met Office's blended forecast for about 8,700 places: loaded in the background, read per request.
//!
//! A `List` job finds the newest files and queues one `Load` per parameter. That job merges them into the stored
//! object, writes it under a new key, and then points the parameter's row in the database at it. A request reads
//! those rows and one short range of each object.

mod archive;
mod forecast;
mod list;
mod load;
mod nearest;
mod store;

#[allow(unused_imports, reason = "for `truth`, which scores the archived forecasts")]
pub use archive::{Archived, archived};
pub use forecast::forecast;
#[allow(unused_imports, reason = "for `truth`, which matches stations to forecast sites")]
pub use store::newest_sites as sites;
pub use store::{RAIN_ROW, TEMPERATURE_ROW};

use crate::{jobs, versions};
use list::Reach;
use serde::{Deserialize, Serialize};
use sl_core::{Error, Fault, Ports, Result, UnixTime, time::HOUR};
use sl_metoffice::param;

const PROVIDER: &str = "met-office-spot";
/// Longer than a queue lets a job run, so a lease ends early only when its job is dead.
const LEASE_SECS: u32 = 16 * 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Job {
    /// Finds the newest files and queues a `Load` for each parameter.
    List(Reach),
    Load {
        param: String,
        reach: Reach,
        /// Valid and base time of each file.
        files: Vec<(UnixTime, UnixTime)>,
    },
    /// Keeps what was forecast on the evening before each day, for the receipts.
    Archive,
    /// Deletes what is past its date.
    Tidy,
}

fn upstream(fault: impl Into<Fault>) -> Error {
    Error::upstream(PROVIDER, fault.into())
}

/// A complete refresh every three hours, the near hours every hour in between.
pub async fn plan(ports: &Ports, now: UnixTime) -> Result<Vec<Job>> {
    let done = ports.db.states(DONE).await?;
    let is_due = |task: Task| !done.iter().any(|s| s.key == task.row() && s.value == task.slot(now));
    // A complete refresh does the near hours as well.
    let is_fresh = done.iter().any(|s| s.key == Task::ListAll.row() && s.updated_at >= now.hour_floor());
    let mut jobs = Vec::new();
    if is_due(Task::ListAll) {
        jobs.push(Job::List(Reach::All));
    } else if is_due(Task::ListNear) && !is_fresh {
        jobs.push(Job::List(Reach::Near));
    }
    if is_due(Task::Archive) {
        jobs.push(Job::Archive);
    }
    if is_due(Task::Tidy) {
        jobs.push(Job::Tidy);
    }
    Ok(jobs)
}

pub async fn run(ports: &Ports, job: Job, now: UnixTime) -> Result<()> {
    match job {
        Job::Load { param, reach, files } => {
            let spec = param::spec(&param).ok_or(Error::InvalidInput("not a parameter we load"))?;
            let lease = format!("gb.spot.load.{param}");
            if !ports.db.lease(&lease, LEASE_SECS, now).await? {
                return Err(Error::Busy { retry_after_secs: 60 });
            }
            let result = load::load(ports, spec, reach, files, now).await;
            ports.db.release(&lease).await?;
            result
        }
        Job::List(Reach::All) => once(ports, Task::ListAll, now, list::list(ports, Reach::All, now)).await,
        Job::List(Reach::Near) => once(ports, Task::ListNear, now, list::list(ports, Reach::Near, now)).await,
        Job::Archive => once(ports, Task::Archive, now, archive::keep(ports, now)).await,
        Job::Tidy => once(ports, Task::Tidy, now, tidy(ports, now)).await,
    }
}

async fn tidy(ports: &Ports, now: UnixTime) -> Result<()> {
    archive::tidy(ports, now).await?;
    store::tidy(ports).await?;
    versions::tidy(ports, now).await
}

const DONE: &str = "gb.spot.done.";

/// Work that is due once per slot of time. The planner names it again and again until its row says it was done.
#[derive(Debug, Clone, Copy)]
enum Task {
    ListAll,
    ListNear,
    Archive,
    Tidy,
}

impl Task {
    fn row(self) -> String {
        let name = match self {
            Self::ListAll => "list-all",
            Self::ListNear => "list-near",
            Self::Archive => "archive",
            Self::Tidy => "tidy",
        };
        format!("{DONE}{name}")
    }

    fn slot(self, now: UnixTime) -> String {
        let every = match self {
            Self::ListAll => 3 * HOUR,
            Self::ListNear | Self::Archive => HOUR,
            Self::Tidy => 24 * HOUR,
        };
        UnixTime(now.0.div_euclid(every) * every).stamp()
    }
}

/// Runs `work` unless this slot is done already, or somebody else is at it. The planner will ask again.
async fn once(
    ports: &Ports,
    task: Task,
    now: UnixTime,
    work: impl Future<Output = Result<()>>,
) -> Result<()> {
    let (row, slot) = (task.row(), task.slot(now));
    if !ports.db.lease(&row, LEASE_SECS, now).await? {
        return Ok(());
    }
    let done = ports.db.state(&row).await?.is_some_and(|s| s.value == slot);
    let result = if done { Ok(()) } else { work.await };
    if result.is_ok() && !done {
        ports.db.set_state(&row, &slot, now).await?;
    }
    ports.db.release(&row).await?;
    result
}

fn to_queue(job: Job) -> Result<sl_core::Job> {
    Ok(sl_core::Job::Region { region: "gb".to_owned(), job: jobs::to_value(&jobs::Job::Spot(job))? })
}
