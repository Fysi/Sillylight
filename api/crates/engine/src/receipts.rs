//! Marking our own homework.

use crate::{Scene, near_rain::Odds};
use sl_core::{Bucket, Chance, Check, DayTally, Probability, RainEvent, Receipts, Say};
use std::collections::BTreeSet;

/// The Receipts screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Marks {
    /// Shown first, never hidden. [`Say::NoMisses`] when there was none in a fortnight that was scored.
    pub worst_miss: Option<Say>,
    pub score: Option<Say>,
    /// Firm calls that nobody could judge, over the days that `score` is about.
    pub undecided_calls: u32,
    /// The last fortnight at this place, newest first.
    pub fortnight: Vec<Check>,
    /// How chances turned out across the whole region, live and replayed kept apart.
    pub region: Vec<Reliability>,
}

/// "When we said about 70%, it rained 68 times in 100."
#[derive(Debug, Clone, PartialEq)]
pub struct Reliability {
    pub replayed: bool,
    /// What counted as rain. One entry for each event and each of live and replayed.
    pub event: RainEvent,
    /// Independent days behind it. Below 30, clients show counts and no percentages.
    pub days: u32,
    pub bins: Vec<Bin>,
    /// Share of the error removed compared with always saying the average: 1 is perfect, and below 0 is worse than
    /// the average. `None` below 30 days.
    pub skill: Option<f64>,
    /// Gauges left out because they missed too many minutes.
    pub undecided: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bin {
    /// Average of what we said, 0 to 1.
    pub said: f64,
    pub happened: u32,
    pub of: u32,
}

const FORTNIGHT_DAYS: i64 = 14;
/// With fewer days than this a good score is luck. Our judgement: in our own backtest, 6% of stations looked worse
/// than guessing after 24 hours spread over 9 days, by luck alone.
const TOO_EARLY_DAYS: usize = 10;
/// Days before a rate means anything. Stations share their weather, so a day counts once however many there are.
/// Our judgement, from about 40 independent samples a day over the whole UK.
const ENOUGH_DAYS: usize = 30;

pub fn marks(scene: Scene<'_>, receipts: &Receipts) -> Marks {
    let today = scene.clock.local_day(scene.now);
    let is_recent = |check: &&Check| scene.clock.local_day(check.window.from) >= today - FORTNIGHT_DAYS;
    let mut fortnight: Vec<Check> = receipts.here.iter().filter(is_recent).cloned().collect();
    fortnight.sort_by_key(|check| std::cmp::Reverse(check.window.from));
    Marks {
        worst_miss: worst_miss(&fortnight),
        score: score(&receipts.here),
        undecided_calls: undecided(&receipts.here),
        region: reliability(&receipts.region),
        fortnight,
    }
}

/// What happened, once it is known for sure.
fn outcome(check: &Check) -> Option<bool> {
    check.happened.filter(|_| !check.pending)
}

/// Days on which one of our own forecasts was scored. A replay is no proof of what we would have said.
fn live_days(checks: &[Check]) -> usize {
    let live = checks.iter().filter(|check| !check.replayed && outcome(check).is_some());
    live.map(|check| check.date.as_str()).collect::<BTreeSet<_>>().len()
}

/// The call furthest on the wrong side of a coin toss, replayed or not: a miss is never left out. The newest of
/// equals.
fn worst_miss(newest_first: &[Check]) -> Option<Say> {
    let misses = newest_first.iter().filter_map(missed_by).filter(|(by, _)| *by > 50);
    let worst = misses.reduce(|a, b| if b.0 > a.0 { b } else { a }).map(|(_, say)| say);
    let days = count(live_days(newest_first));
    worst.or_else(|| (days > 0).then_some(Say::NoMisses { days }))
}

/// How far the chance that people saw was from what happened, in points.
fn missed_by(check: &Check) -> Option<(u8, Say)> {
    let rained = outcome(check)?;
    let chance = Chance::from(check.said);
    let by = if rained { 100 - chance.percent() } else { chance.percent() };
    let (day, event, replayed) = (check.window.from, check.event, check.replayed);
    Some((by, Say::WorstMiss { day, chance, event, rained, replayed }))
}

/// Our own live forecasts that made a firm call, once nothing more is waited for. `None` when nobody could judge it.
fn firm_calls(checks: &[Check]) -> impl Iterator<Item = (Chance, Option<bool>)> {
    let ours = checks.iter().filter(|check| !check.replayed && !check.pending);
    ours.map(|check| (Chance::from(check.said), check.happened)).filter(|(said, _)| said.is_firm())
}

/// The radar cannot tell on days with a little rain. Those are the hard ones, so the score has to say how many it is
/// without.
fn undecided(checks: &[Check]) -> u32 {
    count(firm_calls(checks).filter(|(_, happened)| happened.is_none()).count())
}

/// Firm calls that came good. Where the radar is the judge, it is wrong itself on about 6 days in 100.
fn score(checks: &[Check]) -> Option<Say> {
    let judged = firm_calls(checks).filter_map(|(said, happened)| Some(happened? == (said.percent() > 50)));
    let (right, of) = judged.fold((0, 0), |(right, of), good| (right + u32::from(good), of + 1));
    let undecided = undecided(checks);
    let is_early = live_days(checks) < TOO_EARLY_DAYS;
    match of {
        0 => None,
        _ if is_early => Some(Say::TooEarlyToScore { right, of, undecided }),
        _ => Some(Say::Score { right, of, undecided }),
    }
}

fn reliability(tallies: &[DayTally]) -> Vec<Reliability> {
    let key = |tally: &DayTally| (tally.replayed, tally.event.period_h, tally.event.min_mm_e2);
    let keys: BTreeSet<_> = tallies.iter().filter(|tally| has_pairs(tally)).map(key).collect();
    let one =
        |wanted| summary(tallies.iter().filter(|tally| key(tally) == wanted && has_pairs(tally)).collect());
    keys.into_iter().filter_map(one).collect()
}

fn has_pairs(tally: &DayTally) -> bool {
    tally.buckets.iter().any(|bucket| bucket.said > 0)
}

fn summary(tallies: Vec<&DayTally>) -> Option<Reliability> {
    let first = tallies.first()?;
    let days = distinct_days(&tallies);
    let bins: Vec<Bin> = (0..first.buckets.len()).filter_map(|i| add_up(&tallies, i)).collect();
    let squared_error = tallies.iter().map(|tally| tally.squared_error).sum();
    let skill = if days < ENOUGH_DAYS { None } else { skill(&bins, squared_error) };
    let undecided = tallies.iter().fold(0_u32, |sum, tally| sum.saturating_add(tally.undecided));
    Some(Reliability {
        replayed: first.replayed,
        event: first.event,
        days: count(days),
        bins,
        skill,
        undecided,
    })
}

fn distinct_days(tallies: &[&DayTally]) -> usize {
    tallies.iter().map(|tally| tally.date.as_str()).collect::<BTreeSet<_>>().len()
}

/// One bucket over all days. `None` when nothing fell into it.
fn add_up(tallies: &[&DayTally], bucket: usize) -> Option<Bin> {
    let total =
        tallies.iter().filter_map(|tally| tally.buckets.get(bucket)).fold(Bucket::default(), |a, b| Bucket {
            said: a.said.saturating_add(b.said),
            happened: a.happened.saturating_add(b.happened),
            sum: a.sum + b.sum,
        });
    let said = Probability::clamped(total.sum / f64::from(total.said))?.get();
    (total.said > 0).then_some(Bin { said, happened: total.happened, of: total.said })
}

/// Brier skill against always saying the average of these same days. It is `None` when it always rained or never
/// did, because then the average is perfect.
fn skill(bins: &[Bin], squared_error: f64) -> Option<f64> {
    let of: f64 = bins.iter().map(|bin| f64::from(bin.of)).sum();
    let happened: f64 = bins.iter().map(|bin| f64::from(bin.happened)).sum();
    let guessing = happened * (1.0 - happened / of);
    let skill = 1.0 - squared_error / guessing;
    (guessing > 0.0 && skill.is_finite()).then_some(skill)
}

/// "When we say 70%, it rains 7 times in 10", for chances like this one. Live forecasts of the same event only, and
/// only when there were such chances on enough days.
pub(crate) fn track_record(receipts: &Receipts, odds: Odds) -> Option<Say> {
    let event = odds.event?;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0 to 10 fits")]
    let bucket = ((odds.chance.get() * 10.0) as usize).min(9);
    let said_so = |tally: &&DayTally| {
        !tally.replayed && tally.event == event && tally.buckets.get(bucket).is_some_and(|b| b.said > 0)
    };
    let tallies: Vec<&DayTally> = receipts.region.iter().filter(said_so).collect();
    let bin = add_up(&tallies, bucket).filter(|_| distinct_days(&tallies) >= ENOUGH_DAYS)?;
    let chance = Probability::clamped(bin.said)?.into();
    Some(Say::TrackRecord { chance, happened: bin.happened, of: bin.of })
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
