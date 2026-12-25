use crate::camera::CameraState;
use crate::render::{ClipBox, ClipPlane, Lighting};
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
    /// The light at this keyframe. `None`: the keyframe does not set the light (keyframes of
    /// older project files, and generated turntables); the light then stays as it is.
    #[serde(default)]
    pub lighting: Option<Lighting>,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframe_of_an_older_project_has_no_light() {
        let k = Keyframe {
            time: 1.5,
            camera: CameraState::default(),
            clip_box: ClipBox::default(),
            clip_plane: ClipPlane::default(),
            easing: Easing::Smooth,
            lighting: Some(Lighting::default()),
        };
        let mut json: serde_json::Value = serde_json::to_value(k).unwrap();
        // Round trip with the light.
        assert_eq!(serde_json::from_value::<Keyframe>(json.clone()).unwrap(), k);
        // A file written before the light was stored.
        json.as_object_mut().unwrap().remove("lighting");
        let old: Keyframe = serde_json::from_value(json).unwrap();
        assert_eq!(old, Keyframe { lighting: None, ..k });
    }
}
