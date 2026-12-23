//! Headless simulation, scene loading, and Pilot tuning for Orbital Rebellion.

pub mod combat;
pub mod frame;
pub mod frame_combat;
pub mod scene;
pub mod sim;
pub mod traversal;
pub mod tuning;

pub use combat::{
    CombatEvent, DUMMY_HALF_EXTENTS, DroppedWeaponSnapshot, DummySnapshot, PICKUP_INTERACT_RANGE,
    TRACER_LIFETIME_SEC, TracerSnapshot, WeaponCatalog, WeaponKind, WeaponSpec, WeaponState,
};
pub use frame::{
    ArmRigGeometry, CameraMode, ChassisPowerState, FrameCameraSnapshot, FrameEvent,
    FrameModelKind, FramePartKind, FramePrototype, FrameRigParts, FrameSnapshot, FrameTuning,
    LanternCoreId, RigJointPivots,
};
pub use frame_combat::{
    ActiveGraftSnapshot, ArmPoseSnapshot, ArmSide, DroppedFrameWeaponSnapshot, FrameCombatEvent,
    FrameCombatSnapshot, FrameRigDimensions, FrameWeaponKind, FrameWeaponSpec, LimbSocket,
    LimbState, SeveredLimbDebrisSnapshot, SocketSparkSmokeSnapshot, limb_local_bounds,
    socket_local_offset, solve_two_bone_ik,
};
pub use scene::{
    ColliderSpec, FrameSpawn, FrameWeaponPickupSpawn, GrappleAnchor, GrappleAnchorKind,
    SceneCollider, SceneMesh, SceneVertex, SectorScene, TargetDummySpawn, WeaponPickupSpawn,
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
