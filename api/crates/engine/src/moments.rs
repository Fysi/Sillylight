//! Watching a time and place until the forecast makes its mind up.

use crate::Scene;
use serde::{Deserialize, Serialize};
use sl_core::{Between, Chance, Input, NearForecast, Say, Source, UnixTime, Versions, time::HOUR};

/// Everything remembered about one watched moment. Stored as JSON, so new fields need `#[serde(default)]`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Progress {
    /// Oldest first, at least 3 hours apart, and no more than the rules need.
    #[serde(default)]
    pub looks: Vec<Look>,
    /// Oldest first, at most three in a lifetime.
    #[serde(default)]
    pub notices: Vec<Notice>,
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

/// Adds a look, decides whether it is worth a notice, and says when to look again.
pub fn look(
    scene: Scene<'_>,
    _window: Between,
    before: Progress,
    _evidence: Evidence<'_>,
) -> (Progress, UnixTime) {
    (before, scene.now.plus(6 * HOUR))
}

/// What to say about a moment, headline first.
pub fn describe(_scene: Scene<'_>, _window: Between, _progress: &Progress) -> Vec<Say> {
    Vec::new()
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
