use crate::anim::Animation;
use crate::camera::CameraState;
use crate::load::LoadOptions;
use crate::render::RenderSettings;
use crate::tf::TransferFunction;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Current project file format version.
pub const PROJECT_VERSION: u32 = 1;

/// Reference to the dataset a project was made with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DatasetRef {
    /// Dataset folder, or a single volume file.
    pub path: PathBuf,
    pub load: LoadOptions,
}

/// Everything needed to restore a viewing session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    pub dataset: Option<DatasetRef>,
    pub tf: TransferFunction,
    pub camera: CameraState,
    pub render: RenderSettings,
    pub animation: Animation,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            version: PROJECT_VERSION,
            dataset: None,
            tf: TransferFunction::default(),
            camera: CameraState::default(),
            render: RenderSettings::default(),
            animation: Animation::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_json_roundtrip() {
        let p = Project::default();
        let s = serde_json::to_string(&p).unwrap();
        let q: Project = serde_json::from_str(&s).unwrap();
        assert_eq!(p, q);
    }
}
