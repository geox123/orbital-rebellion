//! Headless simulation, scene loading, and Pilot tuning for Orbital Rebellion.

pub mod combat;
pub mod frame;
pub mod scene;
pub mod sim;
pub mod traversal;
pub mod tuning;

pub use combat::{
    CombatEvent, DUMMY_HALF_EXTENTS, DroppedWeaponSnapshot, DummySnapshot, PICKUP_INTERACT_RANGE,
    TRACER_LIFETIME_SEC, TracerSnapshot, WeaponCatalog, WeaponKind, WeaponSpec, WeaponState,
};
pub use frame::{
    CameraMode, ChassisPowerState, FrameCameraSnapshot, FrameEvent, FrameModelKind, FramePrototype,
    FrameSnapshot, FrameTuning, LanternCoreId,
};
pub use scene::{
    ColliderSpec, FrameSpawn, GrappleAnchor, GrappleAnchorKind, SceneCollider, SceneMesh,
    SceneVertex, SectorScene, TargetDummySpawn, WeaponPickupSpawn,
};
pub use sim::{FIXED_DT, HeadlessSimulation, PilotInput, PilotSnapshot};
pub use traversal::TraversalState;
pub use tuning::PilotTuning;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("failed to read {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse RON tuning: {0}")]
    Ron(String),
    #[error("failed to load glTF scene: {0}")]
    Gltf(String),
}
