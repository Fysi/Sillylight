//! Watching a time and place until the forecast makes its mind up.

use crate::{Scene, moments_count::count};
use serde::{Deserialize, Serialize};
use sl_core::{
    Between, Chance, Input, LocalClock, NearForecast, Probability, RainEvent, Say, Source, UnixTime,
    Versions,
    source::credit,
    time::{DAY, HOUR, MINUTE},
};

/// Everything remembered about one watched moment. Stored as JSON, so new fields need `#[serde(default)]`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Progress {
    /// Oldest first, and no more than the rules need. [`look`] asks to be called at least 3 hours apart. All but
    /// the newest have only what the rules need.
    #[serde(default)]
    pub looks: Vec<Look>,
    /// Oldest first, at most three in a lifetime.
    #[serde(default)]
    pub notices: Vec<Notice>,
    /// Which way the forecast has settled, `true` for dry. `None` while it can still go either way.
    #[serde(default)]
    pub settled_dry: Option<bool>,
}

/// One look at the forecast for the moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub at: UnixTime,
    /// When the evidence was made. Two looks at the same run count as one.
    #[serde(default)]
    pub issued_at: Option<UnixTime>,
    pub state: MomentState,
    /// Chance that it stays dry, as the best source for that distance puts it.
    pub dry: Option<Chance>,
    /// Whether that chance is past one of the limits for settling. Kept because `dry` is rounded.
    #[serde(default)]
    pub decisive: bool,
    /// When the source of `dry` was made. Other than `issued_at` when `dry` is a published chance.
    #[serde(default)]
    pub odds_at: Option<UnixTime>,
    /// The day as each ensemble member sees it, grim to glorious. Empty when it is too far ahead.
    pub skies: Vec<Vec<SkyStep>>,
    /// The stretch the skies cover, which can be longer than the moment. `None` without skies.
    #[serde(default)]
    pub covers: Option<Between>,
    pub step_h: u8,
    /// How many of `skies` stay dry throughout.
    pub dry_versions: u32,
    /// First day the moment comes into range, when it is not there yet.
    pub answer_from: Option<UnixTime>,
    /// What this look should have had and did not. Not the same as being too far ahead.
    #[serde(default)]
    pub missing: Vec<Input>,
    pub sources: Vec<Source>,
}

/// How far along the forecast for a moment is.
///
/// - `too_far`: more than 14 days ahead, so there is no answer yet. `answer_from` says when it comes into range.
/// - `watching`: it can still go either way.
/// - `settled`: the chance of staying dry was 90% or more, or 10% or less, on three looks at least 3 hours apart.
/// - `over`: the window has ended.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MomentState {
    TooFar,
    Watching,
    Settled,
    Over,
}

/// One step of one version. Rain is all the ensembles give us, so it is all that is drawn.
///
/// - `dry`: less than `damp`.
/// - `damp`: from 0.2 mm in an hour, or 0.5 mm in six.
/// - `wet`: from 0.5 mm in an hour, or 1.2 mm in six.
/// - `washout`: from 4 mm in an hour, or 9.8 mm in six.
/// - `unknown`: the version does not say. Not used yet, because a version with gaps is left out.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkyStep {
    Dry,
    Damp,
    Wet,
    Washout,
    Unknown,
}

/// Why there is news about a moment. Each comes at most once, and nothing comes after `final`.
///
/// - `settled`: the forecast has made its mind up.
/// - `flipped`: it had settled, and then three runs in a row said the opposite.
/// - `final`: the last word, 6 hours before the start, or the evening before when that would be at night.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    Settled,
    Flipped,
    Final,
}

/// Keeps the facts it was sent with, because the look it came from is dropped long before a phone that was off
/// gets to hear about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub kind: NoticeKind,
    pub at: UnixTime,
    pub dry: Chance,
    /// How many versions stayed dry, out of `of`. Both 0 when there were none to count.
    pub dry_versions: u32,
    pub of: u32,
}

/// What is known about the window right now.
#[derive(Debug, Clone, Copy, Default)]
pub struct Evidence<'a> {
    /// Its published windows are the only calibrated odds. Hourly chances may not be multiplied together.
    pub near: Option<&'a NearForecast>,
    pub versions: Option<&'a Versions>,
    /// Inputs that failed, as opposed to not being there yet.
    pub missing: &'a [Input],
}

/// Settled is a chance of staying dry of this much or more, or of this much or less...
///
/// Provisional, like the next three: measured in December 2026 on nine wet, westerly days, single hours and up to
/// 56 hours ahead.
const SETTLED: (f64, f64) = (0.9, 0.1);
/// ...on this many looks...
const SETTLED_LOOKS: usize = 3;
/// ...this far apart, because hourly runs of the UK ensemble share 15 of their 18 members.
const LOOKS_APART_SECS: i64 = 3 * HOUR;
/// Flipped is this many runs in a row on the other side of 50%.
const FLIPPED_RUNS: usize = 3;
/// The last word comes this long before the start. Our judgement.
const FINAL_SECS: i64 = 6 * HOUR;
/// How long before midnight a last word comes that would otherwise fall between 10 at night and 8 in the morning. Our
/// judgement.
const EVENING_SECS: i64 = 4 * HOUR;

/// Global ensembles run for 15 days, and the newest run can be most of a day old.
const REACH_SECS: i64 = 14 * DAY;
/// The UK ensemble starts a run every hour, so nothing changes sooner.
const NEW_RUN_SECS: i64 = HOUR;
/// Collecting the versions for a new moment takes a few minutes.
const COLLECTING_SECS: i64 = 10 * MINUTE;
/// How long before the start to look how often. The UK ensemble joins in at about 5 days. Our judgement.
const FAR_SECS: i64 = 5 * DAY;
const NEAR_SECS: i64 = 2 * DAY;

/// Odds arrive as 32-bit numbers, so 90% can be a hair less.
const ROUNDING: f64 = 1e-6;

/// Adds a look, decides whether it is worth a notice, and says when to look again.
///
/// Once the moment has begun nothing is added: a chance for the whole of it means nothing any more.
pub fn look(
    scene: Scene<'_>,
    window: Between,
    before: Progress,
    evidence: Evidence<'_>,
) -> (Progress, UnixTime) {
    let now = scene.now;
    if now >= window.from {
        let next = if now < window.to { window.to } else { now.plus(DAY) };
        return (before, next);
    }
    // At the first look somebody is watching the screen, and the last word is more use later.
    let last_word_at = last_word_at(scene.clock, window);
    let time_for_last_word = now >= last_word_at && !before.looks.is_empty();
    let mut progress = before;
    let look = Look::at(now, window, evidence);
    // Whatever a later look still lacks can wait for the look after it.
    let is_new = progress.looks.last().is_none_or(|before| before.answer_from.is_some());
    let wait = if is_new && look.is_collecting() { COLLECTING_SECS } else { wait_after(&look, window) };
    // Straight to the last word when there is no room for another look before it, so that it is not late.
    let until_last_word = last_word_at.since(now);
    let last_word_is_next = (LOOKS_APART_SECS..LOOKS_APART_SECS + wait).contains(&until_last_word);
    let next = if last_word_is_next { last_word_at } else { now.plus(wait) };
    progress.add(look);
    let change = progress.judge();
    if let Some(kind) = progress.news(change, time_for_last_word) {
        progress.notify(kind);
    }
    // A look after the start would add nothing.
    (progress, if next < window.from { next } else { window.to })
}

/// Seconds until the next look.
fn wait_after(look: &Look, window: Between) -> i64 {
    let lead = window.from.since(look.at);
    match (look.answer_from, look.dry) {
        (Some(in_reach), _) => in_reach.since(look.at).clamp(NEW_RUN_SECS, DAY),
        // What was missing may have arrived by then.
        (None, None) => NEW_RUN_SECS,
        _ if lead > FAR_SECS => DAY,
        _ if lead > NEAR_SECS => 2 * LOOKS_APART_SECS,
        _ => LOOKS_APART_SECS,
    }
}

/// Never at night: for a moment in the morning, it is the evening before.
fn last_word_at(clock: &dyn LocalClock, window: Between) -> UnixTime {
    let at = window.from.plus(-FINAL_SECS);
    if (8..22).contains(&clock.local(at).hour) {
        at
    } else {
        // Three hours after any time of the night is the day it ends. Counting back from that day's midnight keeps
        // clear of the hour at which clocks change.
        clock.midnight(at.plus(3 * HOUR)).plus(-EVENING_SECS)
    }
}

impl Look {
    fn at(now: UnixTime, window: Between, evidence: Evidence<'_>) -> Self {
        let counted = evidence.versions.and_then(|v| Some((v, count(v, window)?)));
        let published = evidence.near.and_then(|near| Some((near, published_dry(near, window)?)));
        let mut sources = Vec::new();
        credit(&mut sources, published.iter().flat_map(|(near, _)| near.sources.iter().cloned()));
        credit(&mut sources, counted.iter().flat_map(|(versions, _)| versions.sources.iter().cloned()));
        let odds = match (published, &counted) {
            (Some((_, published)), _) => Some(published),
            (None, Some((versions, count))) => {
                counted_dry(count.dry, count.of()).map(|dry| (dry, versions.issued_at))
            }
            (None, None) => None,
        };
        let (dry, odds_at) = odds.unzip();
        let in_reach_at = window.to.plus(-REACH_SECS);
        let too_far = dry.is_none() && now < in_reach_at;
        let look = Self {
            at: now,
            issued_at: odds_at,
            state: if too_far { MomentState::TooFar } else { MomentState::Watching },
            dry: dry.map(Chance::from),
            decisive: dry.is_some_and(is_decisive),
            odds_at,
            skies: Vec::new(),
            covers: None,
            step_h: 0,
            dry_versions: 0,
            answer_from: too_far.then_some(in_reach_at),
            missing: evidence.missing.to_vec(),
            sources,
        };
        match counted {
            None => look,
            Some((versions, count)) => Self {
                issued_at: Some(versions.issued_at),
                step_h: versions.step_h,
                covers: Some(count.covers),
                dry_versions: count.dry,
                skies: count.skies,
                ..look
            },
        }
    }

    /// Without what only the newest look needs.
    fn for_the_rules(self) -> Self {
        Self {
            skies: Vec::new(),
            covers: None,
            dry_versions: 0,
            missing: Vec::new(),
            sources: Vec::new(),
            ..self
        }
    }

    /// Whether the chance is on the dry side of 50%, or on the wet side. 50% itself is on neither.
    ///
    /// Uses the rounded chance, so that a notice never says "dry" about a number that reads as wet.
    fn is_on_side(&self, dry: bool) -> bool {
        self.dry.is_some_and(|chance| if dry { chance.percent() > 50 } else { chance.percent() < 50 })
    }

    /// Whether everything it shows points one way. A published chance and the count can disagree.
    fn agrees(&self, dry: bool) -> bool {
        let of = self.versions();
        let twice = self.dry_versions.saturating_mul(2);
        self.is_on_side(dry) && (of == 0 || if dry { twice > of } else { twice < of })
    }

    /// The versions were asked for and are on their way.
    fn is_collecting(&self) -> bool {
        self.skies.is_empty() && self.answer_from.is_none() && !self.missing.contains(&Input::Versions)
    }

    fn versions(&self) -> u32 {
        u32::try_from(self.skies.len()).unwrap_or(u32::MAX)
    }
}

/// The published chance that the whole window stays dry and when it was made, if there is one for exactly this
/// window.
fn published_dry(near: &NearForecast, window: Between) -> Option<(Probability, UnixTime)> {
    if !near.calibrated {
        return None;
    }
    let hours = u8::try_from(window.seconds() / HOUR).ok()?;
    let published = near.windows.iter().find(|w| w.window == window)?;
    let rain = published.odds.chance_of(RainEvent::over(hours))?;
    Some((rain.complement(), published.issued_at))
}

/// The chance behind a count, by Laplace's rule of succession: as if there were two more versions, one dry and one
/// not. So 18 out of 18 is 95%, and three out of three only 80%. `None` when there is nothing to count.
fn counted_dry(dry: u32, of: u32) -> Option<Probability> {
    if of == 0 { None } else { Probability::clamped((f64::from(dry) + 1.0) / (f64::from(of) + 2.0)) }
}

fn is_decisive(dry: Probability) -> bool {
    let (dry_from, wet_to) = SETTLED;
    dry.get() >= dry_from - ROUNDING || dry.get() <= wet_to + ROUNDING
}

impl Progress {
    /// Another look at the same run takes the place of the earlier one, and so does the next look when one had no
    /// answer.
    fn add(&mut self, look: Look) {
        let run = |l: &Look| l.odds_at.or(l.issued_at);
        let mut looks: Vec<Look> = std::mem::take(&mut self.looks)
            .into_iter()
            .filter(|l| l.dry.is_some() && run(l) != run(&look))
            .map(Look::for_the_rules)
            .collect();
        looks.push(look);
        while let [_, newer @ ..] = looks.as_slice()
            && newer.len() >= FLIPPED_RUNS
            && spaced(newer).len() >= SETTLED_LOOKS
        {
            looks.remove(0);
        }
        self.looks = looks;
    }

    /// Applies the rules to the newest look. Returns what changed.
    fn judge(&mut self) -> Option<NoticeKind> {
        let spaced = spaced(&self.looks);
        let last_runs = || self.looks.iter().rev().take(FLIPPED_RUNS);
        let settled_on =
            |dry| spaced.len() == SETTLED_LOOKS && spaced.iter().all(|l| l.decisive && l.is_on_side(dry));
        let flipped_to = |dry| last_runs().count() == FLIPPED_RUNS && last_runs().all(|l| l.is_on_side(dry));
        let newest = self.looks.last()?;
        let change = match self.settled_dry {
            Some(dry) if flipped_to(!dry) && newest.agrees(!dry) => {
                self.settled_dry = None;
                Some(NoticeKind::Flipped)
            }
            Some(_) => None,
            None => {
                let agreed = |dry: &bool| settled_on(*dry) && newest.agrees(*dry);
                self.settled_dry = [true, false].into_iter().find(agreed);
                self.settled_dry.map(|_| NoticeKind::Settled)
            }
        };
        // A look with no answer, or with the other one, can hardly say that the answer is settled.
        let settled_dry = self.settled_dry;
        if let Some(newest) =
            self.looks.last_mut().filter(|l| settled_dry.is_some_and(|dry| l.is_on_side(dry)))
        {
            newest.state = MomentState::Settled;
        }
        change
    }

    /// Which kind of news the newest look is. Each kind once, and nothing after the last word.
    fn news(&self, change: Option<NoticeKind>, time_for_last_word: bool) -> Option<NoticeKind> {
        let told = |kind| self.notices.iter().any(|n| n.kind == kind);
        if told(NoticeKind::Final) {
            return None;
        }
        match change {
            Some(NoticeKind::Flipped) if !told(NoticeKind::Flipped) => change,
            _ if time_for_last_word => Some(NoticeKind::Final),
            Some(NoticeKind::Settled) if !told(NoticeKind::Settled) => change,
            _ => None,
        }
    }

    /// Without a chance there is nothing to tell, and the news waits for a look that has one.
    fn notify(&mut self, kind: NoticeKind) {
        let Some(look) = self.looks.last() else { return };
        let Some(dry) = look.dry else { return };
        self.notices.push(Notice {
            kind,
            at: look.at,
            dry,
            dry_versions: look.dry_versions,
            of: look.versions(),
        });
    }
}

/// The newest look, then going back the next one at least 3 hours older, and so on. At most as many as it takes
/// to settle.
fn spaced(looks: &[Look]) -> Vec<&Look> {
    let mut picked: Vec<&Look> = Vec::with_capacity(SETTLED_LOOKS);
    for look in looks.iter().rev() {
        let apart = picked.last().is_none_or(|later| later.at.since(look.at) >= LOOKS_APART_SECS);
        if apart && picked.len() < SETTLED_LOOKS {
            picked.push(look);
        }
    }
    picked
}

/// Between these the forecast could go either way. Our judgement.
const TOSS_UP_PCT: std::ops::RangeInclusive<u8> = 40..=60;

/// What to say about a moment, headline first. Nothing once it is over.
pub fn describe(scene: Scene<'_>, window: Between, progress: &Progress) -> Vec<Say> {
    let Some(look) = progress.looks.last().filter(|_| scene.now < window.to) else { return Vec::new() };
    if let Some(answer_from) = look.answer_from {
        return vec![Say::MomentTooFar { answer_from }];
    }
    let of = look.versions();
    let mut says = Vec::new();
    says.extend(headline(look, progress));
    // Other headlines have the numbers but not the stretch, which matters when it is not the one asked about.
    if says.is_empty() || look.covers != Some(window) {
        says.extend(look.covers.map(|covers| Say::MomentCount { dry: look.dry_versions, of, covers }));
    }
    if of == 0 {
        says.extend(look.dry.filter(|_| says.is_empty()).map(|dry| Say::MomentChance { dry }));
        let is_collecting = look.is_collecting();
        says.push(if is_collecting {
            Say::MomentCollecting
        } else {
            Say::Missing { input: Input::Versions }
        });
    }
    if look.dry.is_none() && look.missing.contains(&Input::Rain) {
        says.push(Say::Missing { input: Input::Rain });
    }
    says
}

/// Something better to lead with than the bare count.
fn headline(look: &Look, progress: &Progress) -> Option<Say> {
    let (dry_versions, of) = (look.dry_versions, look.versions());
    let chance = look.dry?;
    let toss_up = |chance: Chance| TOSS_UP_PCT.contains(&chance.percent());
    let counted = counted_dry(dry_versions, of).map(Chance::from);
    let last_notice = progress.notices.last();
    match progress.settled_dry {
        // One wobble is not a change of mind, but it is no time to repeat ourselves either.
        Some(dry) if chance.is_firm() && look.agrees(dry) => {
            Some(Say::MomentSettled { dry, dry_versions, of })
        }
        _ if last_notice.is_some_and(|n| n.kind == NoticeKind::Flipped && n.at == look.at) => {
            last_notice.map(describe_notice)
        }
        _ if toss_up(chance) && counted.is_none_or(toss_up) => Some(Say::MomentTossUp { dry_versions, of }),
        _ if of == 0 && last_notice.is_some_and(|n| n.kind == NoticeKind::Final) => {
            Some(Say::MomentFinal { dry: chance })
        }
        _ => None,
    }
}

/// The words of one notice, from what was known when it was sent.
pub fn describe_notice(notice: &Notice) -> Say {
    let Notice { dry, dry_versions, of, .. } = *notice;
    let leans_dry = dry.percent() >= 50;
    match notice.kind {
        NoticeKind::Settled => Say::MomentSettled { dry: leans_dry, dry_versions, of },
        NoticeKind::Flipped => Say::MomentFlipped { dry: leans_dry, dry_versions, of },
        NoticeKind::Final => Say::MomentFinal { dry },
    }
}
