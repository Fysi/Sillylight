//! Everyday questions: washing, windscreen, driest hour.

use crate::{
    Label, Scene, answers_driest::driest_hour, answers_washing::washing, answers_windscreen::windscreen,
};
use serde::{Deserialize, Serialize};
use sl_core::{Between, Input, NearForecast, Patch, Say, Sunshine};

/// What an answer is about.
///
/// - `washing`: when to hang it out, in daylight today or tomorrow, and how long it takes to dry, or that it had
///   better stay in.
/// - `windscreen`: whether it will need scraping between 5 and 10 in the morning. About the glass only: it never says
///   that a road is clear.
/// - `driest_hour`: the hour with the least chance of rain in the next 12 waking hours.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerKind {
    Washing,
    Windscreen,
    DriestHour,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub kind: AnswerKind,
    pub label: Label,
    /// `None` when an input it cannot do without is missing, or with nothing in `missing`, when there is nothing to ask.
    pub say: Option<Say>,
    /// The stretch of time it is about, for drawing on a day line.
    pub window: Option<Between>,
    /// Inputs that would have made it better, or possible.
    pub missing: Vec<Input>,
    /// Whether the user's own patch changed it.
    pub used_patch: bool,
}

/// What the answers may use. The outlook itself is not here, because it can have WeatherNext 3 in it and `near` is
/// share-alike.
#[derive(Clone, Copy)]
pub struct Inputs<'a> {
    pub near: &'a NearForecast,
    pub sunshine: Option<&'a Sunshine>,
    pub patch: Option<&'a Patch>,
}

/// Always one of each kind, in the order to show them.
pub fn answers(scene: Scene<'_>, inputs: Inputs<'_>) -> Vec<Answer> {
    vec![washing(scene, inputs), windscreen(scene, inputs), driest_hour(scene, inputs)]
}
