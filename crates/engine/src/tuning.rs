use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::EngineError;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PilotTuning {
    pub walk_speed: f32,
    pub sprint_speed: f32,
    pub jump_velocity: f32,
    pub double_jump_velocity: f32,
    pub gravity: f32,
    pub eye_height: f32,
    pub capsule_radius: f32,
    pub capsule_half_height: f32,
    pub mouse_sensitivity: f32,
    pub slide_initial_speed: f32,
    pub slide_friction: f32,
    pub slide_min_speed: f32,
    pub slide_eye_height: f32,
    pub slide_capsule_half_height: f32,
    pub wall_run_speed: f32,
    pub wall_run_gravity: f32,
    pub wall_run_max_duration: f32,
    pub wall_run_roll_rad: f32,
    pub wall_kick_normal_speed: f32,
    pub wall_kick_up_speed: f32,
    pub wall_kick_forward_speed: f32,
    pub mantle_max_height: f32,
    pub mantle_reach: f32,
    pub mantle_duration: f32,
    pub grapple_max_range: f32,
    pub grapple_cone_cos: f32,
    pub grapple_pull_speed: f32,
    pub grapple_arrival_distance: f32,
}

impl PilotTuning {
    pub fn load_ron(path: impl AsRef<Path>) -> Result<Self, EngineError> {
        let path = path.as_ref();
        let text = fs::read_to_string(path).map_err(|source| EngineError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::from_ron_str(&text)
    }

    pub fn from_ron_str(text: &str) -> Result<Self, EngineError> {
        ron::from_str(text).map_err(|source| EngineError::Ron(source.to_string()))
    }
}
