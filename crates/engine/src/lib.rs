//! Headless simulation, scene loading, and Pilot tuning for Orbital Rebellion.

pub mod combat;
pub mod finale;
pub mod frame;
pub mod frame_combat;
pub mod hangar;
pub mod knox;
pub mod nav;
pub mod net;
pub mod room_code;
pub mod scene;
pub mod sim;
pub mod skirmish;
pub mod story;
pub mod traversal;
pub mod tuning;
pub mod variants;

pub use combat::{
    CombatEvent, DUMMY_HALF_EXTENTS, DroppedWeaponSnapshot, DummySnapshot, PICKUP_INTERACT_RANGE,
    ShotContact, TRACER_LIFETIME_SEC, TracerSnapshot, WeaponCatalog, WeaponKind, WeaponSpec,
    WeaponState,
};
pub use finale::{
    BASTION_PEDESTAL_POS, DEFAULT_HOLDOUT_DURATION_SEC, FinaleConfig, FinaleEvent, FinalePhase,
    FinaleSnapshot, KNOX_LAST_SHOOTING_BARK, KNOX_THROW_BARK, RUBBLE_SAFETY_POS,
    SKYWARD_BEAM_HEIGHT_M, SkywardBeamSnapshot,
};
pub use frame::{
    ArmRigGeometry, BaseRigLineage, CameraMode, ChassisPowerState, Faction, FrameCameraSnapshot,
    FrameEvent, FrameModelKind, FramePartKind, FramePrototype, FrameRigParts, FrameRole,
    FrameSnapshot, FrameTuning, LanternCoreId, MobilityMultipliers, OverdriveTransition,
    ReactorOverdriveState, RigJointPivots,
};
pub use frame_combat::{
    ActiveGraftSnapshot, ArmPoseSnapshot, ArmSide, DroppedFrameWeaponSnapshot, FrameCombatEvent,
    FrameCombatSnapshot, FrameRigDimensions, FrameWeaponKind, FrameWeaponSpec, LimbSocket,
    LimbState, SeveredLimbDebrisSnapshot, SocketSparkSmokeSnapshot, limb_local_bounds,
    socket_local_offset, solve_two_bone_ik,
};
pub use hangar::{
    BarnHangarProfile, ChassisLoadout, DeploymentSector, EffectiveFrameStats, REPAIR_SCRAP_COST,
    ReactorKind, ReactorModifiers, SALVAGE_SCRAP_REWARD, SalvagedPart, SalvagedPartId,
    SocketPartConfig,
};
pub use knox::{
    KnoxBarkCatalog, KnoxBarkEntry, KnoxBarkEvent, KnoxBarkKey, KnoxBarkTrigger, KnoxCoreState,
    KnoxEvent, KnoxPosture, KnoxSnapshot,
};
pub use nav::{
    BakedNavMap, DualScaleNavMaps, NavActorScale, NavBakePreset, bake_nav_map,
    scene_colliders_to_trimesh,
};
pub use net::{
    AuthoritativeSnapshotPacket, CROWN_SPAWN_PAD, ClientConnectionState, ClientControlMessage,
    ClientNetSession, ClientSessionCore, CosmeticDebrisRecord, FRAME_DROP_COOLDOWN_SEC,
    FrameNetState, HangarNetLoadout, HostNetSession, HostSessionCore, InfantryNetState,
    LobbyPlayerSummary, MAX_HUMAN_PLAYERS, MILITIA_SPAWN_PAD, MatchPhase, NetCoreOwnership,
    NetInputFrame, PlayerId, PlayerNetState, ReliableNetEvent, SNAPSHOT_INTERVAL_SEC,
    SyncedCoreEvent, SyncedGraftRecord, SyncedZoneCapture, ZoneNetState, clamp_multiplayer_frame,
    default_frame_for_faction, default_pilot_display_name, faction_spawn_pad,
    normalize_frame_for_faction, sanitize_display_name,
};
pub use room_code::{RoomCode, RoomCodeError};
pub use scene::{
    CapturePointId, CaptureZoneSpawn, ColliderSpec, FoliageSpawn, FrameSpawn,
    FrameWeaponPickupSpawn, GrappleAnchor, GrappleAnchorKind, SceneCollider, SceneMesh,
    SceneVertex, SectorScene, SpawnerUnitKind, TargetDummySpawn, TreeKind, UnitSpawner,
    WeaponPickupSpawn,
};
pub use sim::{
    BrokenCover, FIXED_DT, HeadlessSimulation, MeleeHit, MeleeKind, MeleePose, PilotInput,
    PilotSnapshot, SquadAction, SquadReport,
};
pub use skirmish::{
    CaptureZoneState, FRAME_TICKET_COST, InfantryBotSnapshot, MatchOutcome, PILOT_MAX_HEALTH,
    PILOT_RESPAWN_DURATION_SEC, PILOT_TICKET_COST, RespawnSectorChoice, SkirmishConfig,
    SkirmishEvent, SkirmishSnapshot, TacticalCommand,
};
pub use story::{GameMode, StoryCampaignState, StoryEvent, StoryMissionStatus, StoryStage};
pub use traversal::TraversalState;
pub use tuning::PilotTuning;
pub use variants::{FrameVariantCatalog, FrameVariantSpec, FrameVisualStyle};

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("failed to read {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("RON serialization/parse error: {0}")]
    Ron(String),
    #[error("entity not found: {0}")]
    NotFound(String),
    #[error("failed to load glTF scene: {0}")]
    Gltf(String),
    #[error("navigation mesh error: {0}")]
    Nav(String),
}
