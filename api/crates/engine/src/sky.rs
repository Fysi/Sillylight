//! What the sky is doing and what it might be about to do.

use crate::{Label, Scene};
use serde::{Deserialize, Serialize};
use sl_core::{Between, NearForecast, RadarLook, Say, UnixTime};
use sl_patch::solar::sun_position;

#[derive(Debug, Clone, PartialEq)]
pub struct Sky {
    pub sun: Sun,
    /// What the live sky draws. `None` for anything not known, which is then not drawn.
    pub live: Live,
    pub moments: Vec<SkyMoment>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sun {
    /// Degrees clockwise from true north.
    pub bearing_deg: f32,
    /// Degrees above the horizon, negative when it is down.
    pub altitude_deg: f32,
    pub rises: Option<UnixTime>,
    pub sets: Option<UnixTime>,
}

/// Values for this hour. All are 0 to 1 unless the name says otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Live {
    pub cloud: Option<f32>,
    pub rain_mm_h: Option<f32>,
    pub snow_chance: Option<f32>,
    pub wind_ms: Option<f32>,
    pub wind_from_deg: Option<f32>,
    pub visibility_m: Option<f32>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkyMomentKind {
    /// Only for a client that is open now.
    Rainbow,
    Sunset,
    FirstFrost,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkyMoment {
    pub kind: SkyMomentKind,
    pub label: Label,
    pub say: Say,
    pub window: Option<Between>,
}

/// The live sky and anything worth looking up for. A first frost can only be promised when `frost_seen` is known
/// to be false.
#[allow(clippy::cast_possible_truncation, reason = "angles")]
pub fn sky(
    scene: Scene<'_>,
    _near: Option<&NearForecast>,
    _radar: Option<&RadarLook>,
    _frost_seen: Option<bool>,
) -> Sky {
    let sun = sun_position(scene.now.0, scene.cell.centre());
    Sky {
        sun: Sun {
            bearing_deg: sun.azimuth as f32,
            altitude_deg: sun.altitude as f32,
            rises: None,
            sets: None,
        },
        live: Live::default(),
        moments: Vec::new(),
    }
}
