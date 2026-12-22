use crate::camera::CameraState;
use crate::render::{ClipBox, ClipPlane};
use serde::{Deserialize, Serialize};

/// Easing applied when leaving a keyframe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Easing {
    Linear,
    #[default]
    Smooth,
}

/// One keyframe of a fly-through ("flight recorder") animation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Keyframe {
    /// Time in seconds from the start of the animation.
    pub time: f32,
    pub camera: CameraState,
    pub clip_box: ClipBox,
    pub clip_plane: ClipPlane,
    #[serde(default)]
    pub easing: Easing,
}

/// Keyframe animation. Keyframes are kept sorted by `time`.
/// Interpolation lives in `rvox-anim`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Animation {
    pub keyframes: Vec<Keyframe>,
    /// Frames per second for playback and export.
    pub fps: f32,
    pub looped: bool,
}

impl Default for Animation {
    fn default() -> Self {
        Self { keyframes: Vec::new(), fps: 30.0, looped: false }
    }
}

impl Animation {
    /// Duration in seconds (time of the last keyframe).
    pub fn duration(&self) -> f32 {
        self.keyframes.iter().map(|k| k.time).fold(0.0, f32::max)
    }
}
