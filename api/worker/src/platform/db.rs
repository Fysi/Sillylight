use async_trait::async_trait;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sl_core::{
    Between, Cell, Error, Result, UnixTime,
    ports::{Budgets, Caps, Installs, Moment, MomentKind, Moments, Report, Reports, Spend, State, States},
    time::{DAY, HOUR, MINUTE},
};
use worker::{D1Result, D1Type, Env, send::IntoSendFuture};

/// D1, which is SQLite. Whatever two requests could race for is one statement or one batch, and a batch is one
/// transaction.
pub struct D1(pub Env);

/// A statement and its values.
type Query<'a> = (&'a str, &'a [D1Type<'a>]);

fn text(value: &str) -> D1Type<'_> {
    D1Type::Text(value)
}

/// `D1Type::Integer` has 32 bits. A whole number in a float is exact to 2^53, and an INTEGER column stores it as an
/// integer.
fn time(at: UnixTime) -> D1Type<'static> {
    D1Type::Real(at.0 as f64)
}

/// The word that serde writes for an enum, so that a row reads back with the same serde.
fn word(kind: impl Serialize) -> Result<String> {
    let value = serde_json::to_value(kind).ok();
    value.and_then(|value| Some(value.as_str()?.to_owned())).ok_or(Error::Internal("not a word"))
}

/// Everything that starts with `?1`. A range, because LIKE cannot use the index here.
const IN_PREFIX: &str = "key >= ?1 AND key < ?1 || char(1114111)";

impl D1 {
    async fn batch<const N: usize>(&self, queries: [Query<'_>; N]) -> Result<[D1Result; N]> {
        let run = async {
            let db = self.0.d1("DB")?;
            let bound = queries.iter().map(|(sql, values)| db.prepare(*sql).bind_refs(*values));
            db.batch(bound.collect::<worker::Result<_>>()?).await
        };
        let results = run.into_send().await.map_err(|error| Error::Storage(reason(&error)))?;
        results.try_into().map_err(|_| Error::Storage("d1 answered something else"))
    }

    async fn ask(&self, sql: &str, values: &[D1Type<'_>]) -> Result<D1Result> {
        let [result] = self.batch([(sql, values)]).await?;
        Ok(result)
    }

    async fn rows<T: DeserializeOwned>(&self, sql: &str, values: &[D1Type<'_>]) -> Result<Vec<T>> {
        rows(&self.ask(sql, values).await?)
    }

    async fn first<T: DeserializeOwned>(&self, sql: &str, values: &[D1Type<'_>]) -> Result<Option<T>> {
        Ok(self.rows(sql, values).await?.into_iter().next())
    }

    /// Runs a write and says how many rows it changed.
    async fn write(&self, sql: &str, values: &[D1Type<'_>]) -> Result<u32> {
        changes(&self.ask(sql, values).await?)
    }
}

/// D1's text can quote a value, so only the kind of failure is kept.
fn reason(error: &worker::Error) -> &'static str {
    let text = error.to_string();
    [
        ("no such table", "d1: no such table, so a migration is missing"),
        ("no such column", "d1: no such column, so a migration is missing"),
        ("constraint", "d1: a constraint failed"),
        ("overloaded", "d1: overloaded"),
    ]
    .iter()
    .find(|(sign, _)| text.contains(sign))
    .map_or("d1", |(_, reason)| reason)
}

fn rows<T: DeserializeOwned>(result: &D1Result) -> Result<Vec<T>> {
    result.results().map_err(|_| Error::Storage("d1: unreadable row"))
}

fn changes(result: &D1Result) -> Result<u32> {
    let changes = result.meta().ok().flatten().and_then(|meta| meta.changes);
    changes.and_then(|n| u32::try_from(n).ok()).ok_or(Error::Storage("d1: no count"))
}

#[derive(Deserialize)]
struct Number {
    n: f64,
}

// ---- Small named facts ----

#[derive(Deserialize)]
struct StateRow {
    key: String,
    value: String,
    updated_at: UnixTime,
}

impl From<StateRow> for State {
    fn from(StateRow { key, value, updated_at }: StateRow) -> Self {
        Self { key, value, updated_at }
    }
}

#[async_trait]
impl States for D1 {
    async fn state(&self, key: &str) -> Result<Option<State>> {
        let sql = "SELECT key, value, updated_at FROM states WHERE key = ?1";
        Ok(self.first::<StateRow>(sql, &[text(key)]).await?.map(Into::into))
    }

    async fn states(&self, prefix: &str) -> Result<Vec<State>> {
        let sql = format!("SELECT key, value, updated_at FROM states WHERE {IN_PREFIX} ORDER BY key");
        Ok(self.rows::<StateRow>(&sql, &[text(prefix)]).await?.into_iter().map(Into::into).collect())
    }

    async fn set_state(&self, key: &str, value: &str, now: UnixTime) -> Result<()> {
        let sql = "INSERT INTO states (key, value, updated_at) VALUES (?1, ?2, ?3)
            ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at";
        self.write(sql, &[text(key), text(value), time(now)]).await.map(|_| ())
    }

    async fn lease(&self, key: &str, secs: u32, now: UnixTime) -> Result<bool> {
        let sql = "INSERT INTO leases (key, until) VALUES (?1, ?2)
            ON CONFLICT (key) DO UPDATE SET until = excluded.until WHERE leases.until <= ?3";
        let until = now.plus(i64::from(secs));
        Ok(self.write(sql, &[text(key), time(until), time(now)]).await? > 0)
    }

    async fn release(&self, key: &str) -> Result<()> {
        self.write("DELETE FROM leases WHERE key = ?1", &[text(key)]).await.map(|_| ())
    }

    async fn forget_states(&self, prefix: &str, before: UnixTime) -> Result<u32> {
        let sql = format!("DELETE FROM states WHERE {IN_PREFIX} AND updated_at < ?2");
        self.write(&sql, &[text(prefix), time(before)]).await
    }

    async fn forget_leases(&self, before: UnixTime) -> Result<u32> {
        self.write("DELETE FROM leases WHERE until < ?1", &[time(before)]).await
    }
}

// ---- Allowances ----

/// When a refused request may come back, or NULL when nothing is in the way: the end of a hold, or else of the
/// longest window without room.
const RETRY_AT: &str = "coalesce(
    (SELECT until FROM holds WHERE account = ?1 AND until > ?2),
    (SELECT max(asked.ends_at)
        FROM (SELECT 60 AS seconds, ?4 AS ends_at, ?7 AS cap
            UNION ALL SELECT 3600, ?5, ?8
            UNION ALL SELECT 86400, ?6, ?9) AS asked
        LEFT JOIN spent
            ON spent.account = ?1 AND spent.seconds = asked.seconds AND spent.ends_at = asked.ends_at
        WHERE coalesce(spent.amount, 0) + ?3 > asked.cap))";

#[derive(Deserialize)]
struct Verdict {
    retry_at: Option<UnixTime>,
}

/// The end of the clock window that `now` is in.
fn window_end(now: UnixTime, seconds: i64) -> UnixTime {
    UnixTime(now.0.div_euclid(seconds).saturating_add(1).saturating_mul(seconds))
}

#[async_trait]
impl Budgets for D1 {
    async fn spend(&self, account: &str, cost: f64, caps: Caps, now: UnixTime) -> Result<Spend> {
        let values = [
            text(account),
            time(now),
            D1Type::Real(cost),
            time(window_end(now, MINUTE)),
            time(window_end(now, HOUR)),
            time(window_end(now, DAY)),
            D1Type::Real(caps.minute),
            D1Type::Real(caps.hour),
            D1Type::Real(caps.day),
        ];
        let ask = format!("SELECT {RETRY_AT} AS retry_at");
        let take = format!(
            "INSERT INTO spent (account, seconds, ends_at, amount)
            SELECT ?1, column1, column2, ?3 FROM (VALUES (60, ?4), (3600, ?5), (86400, ?6))
            WHERE {RETRY_AT} IS NULL
            ON CONFLICT (account, seconds, ends_at) DO UPDATE SET amount = amount + excluded.amount"
        );
        let [verdict, _] = self.batch([(&ask, &values), (&take, &values)]).await?;
        let verdict =
            rows::<Verdict>(&verdict)?.into_iter().next().ok_or(Error::Storage("d1: no verdict"))?;
        Ok(verdict.retry_at.map_or(Spend::Granted, |retry_at| Spend::Refused { retry_at }))
    }

    async fn hold(&self, account: &str, until: UnixTime) -> Result<()> {
        let sql = "INSERT INTO holds (account, until) VALUES (?1, ?2)
            ON CONFLICT (account) DO UPDATE SET until = max(until, excluded.until)";
        self.write(sql, &[text(account), time(until)]).await.map(|_| ())
    }

    async fn spent_today(&self, account: &str, now: UnixTime) -> Result<f64> {
        let sql = "SELECT amount AS n FROM spent WHERE account = ?1 AND seconds = 86400 AND ends_at = ?2";
        let row = self.first::<Number>(sql, &[text(account), time(window_end(now, DAY))]).await?;
        Ok(row.map_or(0.0, |row| row.n))
    }

    async fn forget_spent(&self, before: UnixTime) -> Result<u32> {
        let values = [time(before)];
        let [spent, holds] = self
            .batch([
                ("DELETE FROM spent WHERE ends_at < ?1", &values),
                ("DELETE FROM holds WHERE until < ?1", &values),
            ])
            .await?;
        Ok(changes(&spent)?.saturating_add(changes(&holds)?))
    }
}

// ---- Phones ----

#[derive(Deserialize)]
struct Id {
    id: String,
}

#[async_trait]
impl Installs for D1 {
    async fn add_install(&self, id: &str, token_hash: &str, now: UnixTime) -> Result<()> {
        let sql = "INSERT INTO installs (id, token_hash, made_at) VALUES (?1, ?2, ?3)";
        self.write(sql, &[text(id), text(token_hash), time(now)]).await.map(|_| ())
    }

    async fn install_by_token(&self, token_hash: &str) -> Result<Option<String>> {
        let sql = "SELECT id FROM installs WHERE token_hash = ?1";
        Ok(self.first::<Id>(sql, &[text(token_hash)]).await?.map(|row| row.id))
    }

    /// The rest goes with it: see `ON DELETE CASCADE` in the migrations.
    async fn delete_install(&self, id: &str) -> Result<()> {
        self.write("DELETE FROM installs WHERE id = ?1", &[text(id)]).await.map(|_| ())
    }

    async fn forget_idle_installs(&self, made_before: UnixTime) -> Result<u32> {
        let sql = "DELETE FROM installs WHERE made_at < ?1
            AND NOT EXISTS (SELECT 1 FROM moments WHERE install_id = installs.id)
            AND NOT EXISTS (SELECT 1 FROM reports WHERE install_id = installs.id)";
        self.write(sql, &[time(made_before)]).await
    }
}

// ---- Moments ----

#[derive(Deserialize)]
struct MomentRow {
    id: String,
    install_id: String,
    region: String,
    cell: Cell,
    starts_at: UnixTime,
    ends_at: UnixTime,
    kind: MomentKind,
    created_at: UnixTime,
    progress: String,
    next_check_at: UnixTime,
}

impl From<MomentRow> for Moment {
    fn from(row: MomentRow) -> Self {
        Self {
            id: row.id,
            install_id: row.install_id,
            region: row.region,
            cell: row.cell,
            window: Between { from: row.starts_at, to: row.ends_at },
            kind: row.kind,
            created_at: row.created_at,
            progress: row.progress,
            next_check_at: row.next_check_at,
        }
    }
}

const MOMENT_COLUMNS: &str =
    "id, install_id, region, cell, starts_at, ends_at, kind, created_at, progress, next_check_at";

#[async_trait]
impl Moments for D1 {
    async fn add_moment(&self, moment: &Moment, limit: u32) -> Result<bool> {
        let known = "SELECT count(*) AS n FROM installs WHERE id = ?1";
        let add = format!(
            "INSERT INTO moments ({MOMENT_COLUMNS})
            SELECT ?1, id, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10 FROM installs WHERE id = ?2
            AND (SELECT count(*) FROM moments WHERE install_id = ?2) < ?11
            AND NOT EXISTS (SELECT 1 FROM moments WHERE install_id = ?2
                AND cell = ?4 AND starts_at = ?5 AND ends_at = ?6 AND kind = ?7)"
        );
        let (cell, kind) = (moment.cell.key(), word(moment.kind)?);
        let values = [
            text(&moment.id),
            text(&moment.install_id),
            text(&moment.region),
            text(&cell),
            time(moment.window.from),
            time(moment.window.to),
            text(&kind),
            time(moment.created_at),
            text(&moment.progress),
            time(moment.next_check_at),
            D1Type::Real(f64::from(limit)),
        ];
        let [known, added] =
            self.batch([(known, &[text(&moment.install_id)]), (add.as_str(), &values)]).await?;
        if rows::<Number>(&known)?.iter().all(|row| row.n == 0.0) {
            return Err(Error::NotFound);
        }
        Ok(changes(&added)? > 0)
    }

    async fn moments_of(&self, install_id: &str) -> Result<Vec<Moment>> {
        let sql = format!(
            "SELECT {MOMENT_COLUMNS} FROM moments WHERE install_id = ?1 ORDER BY created_at DESC, rowid DESC"
        );
        Ok(self.rows::<MomentRow>(&sql, &[text(install_id)]).await?.into_iter().map(Into::into).collect())
    }

    async fn moment(&self, install_id: &str, id: &str) -> Result<Option<Moment>> {
        let sql = format!("SELECT {MOMENT_COLUMNS} FROM moments WHERE id = ?1 AND install_id = ?2");
        Ok(self.first::<MomentRow>(&sql, &[text(id), text(install_id)]).await?.map(Into::into))
    }

    async fn delete_moment(&self, install_id: &str, id: &str) -> Result<bool> {
        let sql = "DELETE FROM moments WHERE id = ?1 AND install_id = ?2";
        Ok(self.write(sql, &[text(id), text(install_id)]).await? > 0)
    }

    async fn any_moment_due(&self, now: UnixTime) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM moments WHERE next_check_at <= ?1) AS n";
        Ok(self.first::<Number>(sql, &[time(now)]).await?.is_some_and(|row| row.n > 0.0))
    }

    async fn claim_moment(&self, now: UnixTime, again_at: UnixTime) -> Result<Option<Moment>> {
        let sql = format!(
            "UPDATE moments SET next_check_at = ?2 WHERE id =
                (SELECT id FROM moments WHERE next_check_at <= ?1 ORDER BY next_check_at LIMIT 1)
            RETURNING {MOMENT_COLUMNS}"
        );
        Ok(self.first::<MomentRow>(&sql, &[time(now), time(again_at)]).await?.map(Into::into))
    }

    async fn save_progress(&self, id: &str, progress: &str, next_check_at: UnixTime) -> Result<()> {
        let sql = "UPDATE moments SET progress = ?2, next_check_at = ?3 WHERE id = ?1";
        self.write(sql, &[text(id), text(progress), time(next_check_at)]).await.map(|_| ())
    }

    async fn forget_moments(&self, before: UnixTime) -> Result<u32> {
        self.write("DELETE FROM moments WHERE ends_at < ?1", &[time(before)]).await
    }
}

// ---- Reports ----

#[async_trait]
impl Reports for D1 {
    async fn add_report(&self, report: &Report, limit: u32, since: UnixTime) -> Result<bool> {
        let (cell, kind) = (report.cell.key(), word(report.kind)?);
        let install = [text(&report.install_id)];
        let values = [
            text(&report.id),
            text(&report.install_id),
            text(&cell),
            text(&kind),
            time(report.at),
            time(report.made_at),
            time(since),
            D1Type::Real(f64::from(limit)),
        ];
        let known = "SELECT count(*) AS n FROM installs WHERE id = ?1";
        let add = "INSERT INTO reports (id, install_id, cell, kind, happened_at, made_at)
            SELECT ?1, id, ?3, ?4, ?5, ?6 FROM installs WHERE id = ?2
            AND (SELECT count(*) FROM reports WHERE install_id = ?2 AND made_at > ?7) < ?8";
        let [known, added] = self.batch([(known, &install), (add, &values)]).await?;
        if rows::<Number>(&known)?.iter().all(|row| row.n == 0.0) {
            return Err(Error::NotFound);
        }
        Ok(changes(&added)? > 0)
    }

    async fn forget_reports(&self, before: UnixTime) -> Result<u32> {
        self.write("DELETE FROM reports WHERE made_at < ?1", &[time(before)]).await
    }
}
