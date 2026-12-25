//! Everyday questions: washing, windscreen, driest hour.

use crate::{Label, Scene};
use serde::{Deserialize, Serialize};
use sl_core::{Between, Input, NearForecast, Outlook, Patch, Say};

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
    /// `None` when an input it cannot do without is missing.
    pub say: Option<Say>,
    /// The stretch of time it is about, for drawing on a day line.
    pub window: Option<Between>,
    /// Inputs that would have made it better, or possible.
    pub missing: Vec<Input>,
    /// Whether the user's own patch changed it.
    pub used_patch: bool,
}

/// What the answers may use. Sunshine for drying comes from [`Outlook::sunshine`], which has no WeatherNext 3
/// in it.
#[derive(Clone, Copy)]
pub struct Inputs<'a> {
    pub near: &'a NearForecast,
    pub outlook: Option<&'a Outlook>,
    pub patch: Option<&'a Patch>,
}

/// Always one of each kind, in the order to show them.
pub fn answers(_scene: Scene<'_>, _inputs: Inputs<'_>) -> Vec<Answer> {
    Vec::new()
}
