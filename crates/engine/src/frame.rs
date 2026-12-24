use std::collections::HashMap;
use std::fs;
use std::path::Path;

use glam::{Mat3, Mat4, Vec3};
use serde::{Deserialize, Serialize};

use crate::EngineError;
use crate::frame_combat::{FrameRigDimensions, FrameWeaponKind, FrameWeaponSpec};
use crate::scene::{SceneMesh, SceneVertex, compute_smooth_outline_normals};

/// Faction allegiance in the Orbital Rebellion conflict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Faction {
    ContinentalMilitia,
    OrbitalCrown,
}

impl Faction {
    pub fn label(self) -> &'static str {
        match self {
            Self::ContinentalMilitia => "CONTINENTAL MILITIA",
            Self::OrbitalCrown => "ORBITAL CROWN",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::ContinentalMilitia => "MILITIA",
            Self::OrbitalCrown => "CROWN",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "militia" | "continental_militia" => Some(Self::ContinentalMilitia),
            "crown" | "orbital_crown" => Some(Self::OrbitalCrown),
            _ => None,
        }
    }

    pub fn enemy(self) -> Self {
        match self {
            Self::ContinentalMilitia => Self::OrbitalCrown,
            Self::OrbitalCrown => Self::ContinentalMilitia,
        }
    }
}

/// Tactical combat role shared across both factions' four-variant lineages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FrameRole {
    Assault,
    Recon,
    Breacher,
    Sniper,
}

impl FrameRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::Assault => "ASSAULT",
            Self::Recon => "RECON",
            Self::Breacher => "BREACHER",
            Self::Sniper => "SNIPER",
        }
    }
}

/// Shared physical 7m `.glb` rig family used by all faction variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BaseRigLineage {
    MilitiaGen2,
    CrownGen4,
}

/// Shared-lineage variant for a seven-meter Tactical Frame (4 Gen-II Militia, 4 Gen-IV Crown).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FrameModelKind {
    // Continental Militia — Gen-II salvaged line
    Minuteman,
    RangerCourier,
    IronwallSapper,
    LonghunterRifleman,
    // Orbital Crown — Gen-IV futuristic aerospace line (Royal Dragoon lineage)
    #[serde(alias = "RoyalDragoon")]
    Vanguard,
    Spectre,
    Aegis,
    Arbalest,
    // Story Mode exclusive one-of-a-kind hero Prototype Frame (excluded from Skirmish ROSTER_ALL)
    Prototype,
}

impl FrameModelKind {
    /// Backwards-compatible alias for the baseline Gen-IV Crown assault variant.
    #[allow(non_upper_case_globals)]
    pub const RoyalDragoon: Self = Self::Vanguard;

    /// All eight standard shared-lineage variants across both factions.
    pub const ROSTER_ALL: [Self; 8] = [
        Self::Minuteman,
        Self::RangerCourier,
        Self::IronwallSapper,
        Self::LonghunterRifleman,
        Self::Vanguard,
        Self::Spectre,
        Self::Aegis,
        Self::Arbalest,
    ];

    /// The four standard Continental Militia tactical variants.
    pub const MILITIA_STANDARD: [Self; 4] = [
        Self::Minuteman,
        Self::RangerCourier,
        Self::IronwallSapper,
        Self::LonghunterRifleman,
    ];

    /// The four standard Orbital Crown tactical variants.
    pub const CROWN_STANDARD: [Self; 4] = [
        Self::Vanguard,
        Self::Spectre,
        Self::Aegis,
        Self::Arbalest,
    ];

    /// Returns the four standard skirmish-eligible variants for `faction`.
    pub fn standard_for_faction(faction: Faction) -> [Self; 4] {
        match faction {
            Faction::ContinentalMilitia => Self::MILITIA_STANDARD,
            Faction::OrbitalCrown => Self::CROWN_STANDARD,
        }
    }

    pub fn faction(self) -> Faction {
        match self {
            Self::Minuteman
            | Self::RangerCourier
            | Self::IronwallSapper
            | Self::LonghunterRifleman
            | Self::Prototype => Faction::ContinentalMilitia,
            Self::Vanguard | Self::Spectre | Self::Aegis | Self::Arbalest => Faction::OrbitalCrown,
        }
    }

    pub fn role(self) -> FrameRole {
        match self {
            Self::Minuteman | Self::Vanguard | Self::Prototype => FrameRole::Assault,
            Self::RangerCourier | Self::Spectre => FrameRole::Recon,
            Self::IronwallSapper | Self::Aegis => FrameRole::Breacher,
            Self::LonghunterRifleman | Self::Arbalest => FrameRole::Sniper,
        }
    }

    pub fn base_rig(self) -> BaseRigLineage {
        match self.faction() {
            Faction::ContinentalMilitia => BaseRigLineage::MilitiaGen2,
            Faction::OrbitalCrown => BaseRigLineage::CrownGen4,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Minuteman => "MINUTEMAN MK.II",
            Self::RangerCourier => "RANGER COURIER",
            Self::IronwallSapper => "IRONWALL SAPPER",
            Self::LonghunterRifleman => "LONGHUNTER RIFLEMAN",
            Self::Vanguard => "VANGUARD MK.IV",
            Self::Spectre => "SPECTRE MK.IV",
            Self::Aegis => "AEGIS MK.IV",
            Self::Arbalest => "ARBALEST MK.IV",
            Self::Prototype => "LIBERTY PROTOTYPE XF-01",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            Self::Minuteman => "MIN",
            Self::RangerCourier => "RNG",
            Self::IronwallSapper => "IRN",
            Self::LonghunterRifleman => "LNG",
            Self::Vanguard => "VNG",
            Self::Spectre => "SPC",
            Self::Aegis => "AEG",
            Self::Arbalest => "ARB",
            Self::Prototype => "PRT",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "minuteman" => Some(Self::Minuteman),
            "ranger_courier" => Some(Self::RangerCourier),
            "ironwall_sapper" => Some(Self::IronwallSapper),
            "longhunter_rifleman" => Some(Self::LonghunterRifleman),
            "royal_dragoon" | "vanguard" => Some(Self::Vanguard),
            "spectre" => Some(Self::Spectre),
            "aegis" => Some(Self::Aegis),
            "arbalest" => Some(Self::Arbalest),
            "prototype" => Some(Self::Prototype),
            _ => None,
        }
    }

    pub fn default_glb_path(self) -> &'static str {
        match self.base_rig() {
            BaseRigLineage::MilitiaGen2 => "assets/models/minuteman_7m_rigged.glb",
            BaseRigLineage::CrownGen4 => "assets/models/royal_dragoon_7m_rigged.glb",
        }
    }
}

/// Rigid anatomical sub-mesh group partitioned from a rigged 7m Tactical Frame `.glb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum FramePartKind {
    TorsoAndLegs = 0,
    Head = 1,
    LeftPauldron = 2,
    LeftUpperArm = 3,
    LeftForearm = 4,
    RightPauldron = 5,
    RightUpperArm = 6,
    RightForearm = 7,
}

impl FramePartKind {
    pub const ALL: [Self; 8] = [
        Self::TorsoAndLegs,
        Self::Head,
        Self::LeftPauldron,
        Self::LeftUpperArm,
        Self::LeftForearm,
        Self::RightPauldron,
        Self::RightUpperArm,
        Self::RightForearm,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::TorsoAndLegs => "torso_and_legs",
            Self::Head => "head",
            Self::LeftPauldron => "left_pauldron",
            Self::LeftUpperArm => "left_upper_arm",
            Self::LeftForearm => "left_forearm",
            Self::RightPauldron => "right_pauldron",
            Self::RightUpperArm => "right_upper_arm",
            Self::RightForearm => "right_forearm",
        }
    }

    fn from_joint_name(name: &str) -> Self {
        match name {
            "mixamorig:Head" | "mixamorig:HeadTop_End" | "headfront" | "mixamorig:Neck" => {
                Self::Head
            }
            "mixamorig:LeftShoulder" => Self::LeftPauldron,
            "mixamorig:LeftArm" => Self::LeftUpperArm,
            "mixamorig:LeftForeArm" => Self::LeftForearm,
            n if n.starts_with("mixamorig:LeftHand") => Self::LeftForearm,
            "mixamorig:RightShoulder" => Self::RightPauldron,
            "mixamorig:RightArm" => Self::RightUpperArm,
            "mixamorig:RightForeArm" => Self::RightForearm,
            n if n.starts_with("mixamorig:RightHand") => Self::RightForearm,
            _ => Self::TorsoAndLegs,
        }
    }
}

/// Bind-pose joint pivots in Frame-local space (`yaw = 0 -> -Z`).
#[derive(Clone, Copy, Debug)]
pub struct RigJointPivots {
    pub neck: Vec3,
    pub head: Vec3,
    pub left_pauldron: Vec3,
    pub left_shoulder: Vec3,
    pub left_elbow: Vec3,
    pub left_wrist: Vec3,
    pub right_pauldron: Vec3,
    pub right_shoulder: Vec3,
    pub right_elbow: Vec3,
    pub right_wrist: Vec3,
}

impl RigJointPivots {
    pub fn pivot_for(self, part: FramePartKind) -> Vec3 {
        match part {
            FramePartKind::TorsoAndLegs => Vec3::ZERO,
            FramePartKind::Head => self.neck,
            FramePartKind::LeftPauldron => self.left_pauldron,
            FramePartKind::LeftUpperArm => self.left_shoulder,
            FramePartKind::LeftForearm => self.left_elbow,
            FramePartKind::RightPauldron => self.right_pauldron,
            FramePartKind::RightUpperArm => self.right_shoulder,
            FramePartKind::RightForearm => self.right_elbow,
        }
    }
}

/// Two-bone arm segment geometry derived from the prototype rig's bind pose.
#[derive(Clone, Copy, Debug)]
pub struct ArmRigGeometry {
    pub shoulder_offset: Vec3,
    pub upper_len: f32,
    pub upper_bind_dir: Vec3,
    pub fore_len: f32,
    pub fore_bind_dir: Vec3,
}

impl ArmRigGeometry {
    fn from_joints(shoulder: Vec3, elbow: Vec3, wrist: Vec3, fallback_dir: Vec3) -> Self {
        let upper = elbow - shoulder;
        let fore = wrist - elbow;
        Self {
            shoulder_offset: shoulder,
            upper_len: upper.length().max(0.1),
            upper_bind_dir: upper.normalize_or(fallback_dir),
            fore_len: fore.length().max(0.1),
            fore_bind_dir: fore.normalize_or(fallback_dir),
        }
    }
}

/// Partitioned rigid sub-meshes stored in each part's bind-pivot local space.
#[derive(Clone, Debug)]
pub struct FrameRigParts {
    meshes: [SceneMesh; 8],
    pub pivots: RigJointPivots,
    pub left_arm_rig: ArmRigGeometry,
    pub right_arm_rig: ArmRigGeometry,
}

impl FrameRigParts {
    pub fn mesh(&self, kind: FramePartKind) -> &SceneMesh {
        &self.meshes[kind as usize]
    }
}

/// Identifier for a portable Lantern Core that powers a Tactical Frame Chassis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LanternCoreId(pub u32);

/// Whether a Tactical Frame Chassis is dormant without a Core or powered with one docked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChassisPowerState {
    Inert,
    Powered { core: LanternCoreId },
}

/// Active camera view while piloting a powered Tactical Frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CameraMode {
    #[default]
    ThirdPersonChase,
    FirstPersonCockpit,
}

/// Tunable movement, collision, eject, combat, and camera parameters for a 7m Tactical Frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameTuning {
    pub walk_speed: f32,
    pub dash_speed: f32,
    pub dash_duration: f32,
    pub dash_cooldown: f32,
    pub hop_velocity: f32,
    pub hop_cooldown: f32,
    pub gravity: f32,
    pub capsule_radius: f32,
    pub capsule_half_height: f32,
    pub max_hull: f32,
    pub critical_hull_ratio: f32,
    pub eject_up_velocity: f32,
    pub eject_back_velocity: f32,
    pub embark_range: f32,
    pub cockpit_eye_height: f32,
    pub chase_offset_right: f32,
    pub chase_offset_up: f32,
    pub chase_distance: f32,
    pub head_durability: f32,
    pub arm_durability: f32,
    pub pauldron_durability: f32,
    pub pauldron_damage_absorption: f32,
    pub ik_track_rate: f32,
    pub field_graft_duration: f32,
    pub field_graft_range: f32,
    pub frame_pickup_range: f32,
    pub weapon_specs: Vec<FrameWeaponSpec>,
}

impl FrameTuning {
    pub fn weapon_spec(&self, kind: FrameWeaponKind) -> FrameWeaponSpec {
        self.weapon_specs
            .iter()
            .find(|s| s.kind == kind)
            .cloned()
            .unwrap_or_else(|| kind.spec())
    }

    pub fn embedded_default() -> Self {
        Self::from_ron_str(include_str!("../../../assets/tuning/frame.ron"))
            .expect("embedded assets/tuning/frame.ron must be valid")
    }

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

impl Default for FrameTuning {
    fn default() -> Self {
        Self::embedded_default()
    }
}

/// Loaded prototype mesh, partitioned limb sub-meshes, skeleton joint names, and bounds for a 7m Tactical Frame `.glb`.
/// Vertices are oriented to face local `-Z` to match the simulation yaw convention (`yaw = 0 -> -Z`).
#[derive(Clone, Debug)]
pub struct FramePrototype {
    pub kind: FrameModelKind,
    /// The two production rigs each use one shared base color atlas across all sockets.
    pub albedo: Option<gltf::image::Data>,
    pub mesh: SceneMesh,
    pub parts: FrameRigParts,
    pub joint_names: Vec<String>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
}

impl FramePrototype {
    pub fn height(&self) -> f32 {
        self.bounds_max.y - self.bounds_min.y
    }

    pub fn load_glb(kind: FrameModelKind, path: impl AsRef<Path>) -> Result<Self, EngineError> {
        let path = path.as_ref();
        let (document, buffers, images) =
            gltf::import(path).map_err(|err| EngineError::Gltf(err.to_string()))?;

        // Source prototype GLBs face +Z; rotate 180° around Y so local forward matches engine -Z.
        let forward_fix = Mat4::from_rotation_y(std::f32::consts::PI);

        // Pass 1: record world translations for all glTF nodes (after 180° Y forward fix).
        let mut node_positions: HashMap<usize, Vec3> = HashMap::new();
        for scene in document.scenes() {
            for node in scene.nodes() {
                collect_node_positions(&node, forward_fix, &mut node_positions);
            }
        }

        let mut joint_names = Vec::new();
        let mut joint_parts = Vec::new();
        let mut named_pivots: HashMap<String, Vec3> = HashMap::new();
        if let Some(skin) = document.skins().next() {
            for joint in skin.joints() {
                let name = joint.name().unwrap_or("unnamed_joint").to_string();
                let pos = node_positions
                    .get(&joint.index())
                    .copied()
                    .unwrap_or(Vec3::ZERO);
                named_pivots.insert(name.clone(), pos);
                joint_parts.push(FramePartKind::from_joint_name(&name));
                joint_names.push(name);
            }
        }

        let find_pivot = |name: &str| named_pivots.get(name).copied().unwrap_or(Vec3::ZERO);
        let mut pivots = RigJointPivots {
            neck: find_pivot("mixamorig:Neck"),
            head: find_pivot("mixamorig:Head"),
            left_pauldron: find_pivot("mixamorig:LeftShoulder"),
            left_shoulder: find_pivot("mixamorig:LeftArm"),
            left_elbow: find_pivot("mixamorig:LeftForeArm"),
            left_wrist: find_pivot("mixamorig:LeftHand"),
            right_pauldron: find_pivot("mixamorig:RightShoulder"),
            right_shoulder: find_pivot("mixamorig:RightArm"),
            right_elbow: find_pivot("mixamorig:RightForeArm"),
            right_wrist: find_pivot("mixamorig:RightHand"),
        };
        // The GLB stays in its source bind pose. Partition at the original
        // pivots, then fit each rigid sleeve to the same rig used by IK.
        let source = pivots;
        FrameRigDimensions::extend_arm(
            pivots.left_shoulder,
            &mut pivots.left_elbow,
            &mut pivots.left_wrist,
        );
        FrameRigDimensions::extend_arm(
            pivots.right_shoulder,
            &mut pivots.right_elbow,
            &mut pivots.right_wrist,
        );
        let left_arm_rig = ArmRigGeometry::from_joints(
            pivots.left_shoulder,
            pivots.left_elbow,
            pivots.left_wrist,
            Vec3::NEG_X,
        );
        let right_arm_rig = ArmRigGeometry::from_joints(
            pivots.right_shoulder,
            pivots.right_elbow,
            pivots.right_wrist,
            Vec3::X,
        );

        // Pass 2: collect combined mesh and vertex part classifications.
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let mut vertex_parts = Vec::new();
        let mut bounds_min = Vec3::splat(f32::INFINITY);
        let mut bounds_max = Vec3::splat(f32::NEG_INFINITY);

        for scene in document.scenes() {
            for node in scene.nodes() {
                let mut acc = MeshCollectAcc {
                    buffers: &buffers,
                    images: &images,
                    joint_parts: &joint_parts,
                    vertices: &mut vertices,
                    indices: &mut indices,
                    vertex_parts: &mut vertex_parts,
                    bounds_min: &mut bounds_min,
                    bounds_max: &mut bounds_max,
                };
                collect_frame_meshes(&node, forward_fix, &mut acc);
            }
        }

        if vertices.is_empty() || indices.is_empty() {
            return Err(EngineError::Gltf(format!(
                "frame prototype {} contained no triangle geometry",
                path.display()
            )));
        }

        compute_smooth_outline_normals(&mut vertices);

        let meshes = partition_rig_meshes(kind, &vertices, &indices, &vertex_parts, source)?;

        let albedo = document
            .meshes()
            .flat_map(|mesh| mesh.primitives())
            .find_map(|prim| {
                prim.material()
                    .pbr_metallic_roughness()
                    .base_color_texture()
            })
            .and_then(|info| images.into_iter().nth(info.texture().source().index()));
        Ok(Self {
            kind,
            albedo,
            mesh: SceneMesh {
                name: kind.display_name().to_string(),
                material_name: None,
                vertices,
                indices,
            },
            parts: FrameRigParts {
                meshes,
                pivots,
                left_arm_rig,
                right_arm_rig,
            },
            joint_names,
            bounds_min,
            bounds_max,
        })
    }
}

/// Read-only snapshot of a Tactical Frame in the Courtyard.
/// Per-Frame mobility scaling factors derived from the installed reactor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MobilityMultipliers {
    pub walk: f32,
    pub dash: f32,
    pub dash_cooldown: f32,
}

impl Default for MobilityMultipliers {
    fn default() -> Self {
        Self {
            walk: 1.0,
            dash: 1.0,
            dash_cooldown: 1.0,
        }
    }
}

/// Experimental reactor overdrive burst state exclusive to the Story `Prototype` Frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReactorOverdriveState {
    pub active_remaining: f32,
    pub heat: f32,
    pub cooldown_remaining: f32,
}

/// Outcome of advancing `ReactorOverdriveState::tick`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverdriveTransition {
    Activated,
    Cooled,
}

impl ReactorOverdriveState {
    pub const DURATION_SEC: f32 = 4.5;
    pub const COOLDOWN_SEC: f32 = 6.0;
    pub const SPEED_MULT: f32 = 1.35;
    pub const DASH_COOLDOWN_MULT: f32 = 0.50;
    pub const FIRE_RATE_MULT: f32 = 1.40;

    pub fn is_active(self) -> bool {
        self.active_remaining > 0.0
    }

    pub fn can_activate(self) -> bool {
        self.active_remaining <= 0.0 && self.cooldown_remaining <= 0.0
    }

    pub fn speed_mult(self) -> f32 {
        if self.is_active() { Self::SPEED_MULT } else { 1.0 }
    }

    pub fn dash_cooldown_mult(self) -> f32 {
        if self.is_active() {
            Self::DASH_COOLDOWN_MULT
        } else {
            1.0
        }
    }

    pub fn fire_rate_mult(self) -> f32 {
        if self.is_active() {
            Self::FIRE_RATE_MULT
        } else {
            1.0
        }
    }

    pub fn tick(&mut self, activate: bool, dt: f32) -> Option<OverdriveTransition> {
        if activate && self.can_activate() {
            self.active_remaining = Self::DURATION_SEC;
            return Some(OverdriveTransition::Activated);
        }
        if self.active_remaining > 0.0 {
            self.active_remaining = (self.active_remaining - dt).max(0.0);
            self.heat = (self.heat + dt / Self::DURATION_SEC).min(1.0);
            if self.active_remaining == 0.0 {
                self.cooldown_remaining = Self::COOLDOWN_SEC;
            }
        } else if self.cooldown_remaining > 0.0 {
            self.cooldown_remaining = (self.cooldown_remaining - dt).max(0.0);
            self.heat = (self.heat - dt / Self::COOLDOWN_SEC).max(0.0);
            if self.cooldown_remaining == 0.0 {
                self.heat = 0.0;
                return Some(OverdriveTransition::Cooled);
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum AirDash {
    Ready,
    Active(Vec3),
    Spent,
}

#[derive(Clone, Copy, Debug)]
pub struct FrameSnapshot {
    pub id: u32,
    pub kind: FrameModelKind,
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub grounded: bool,
    pub power: ChassisPowerState,
    pub hull: f32,
    pub max_hull: f32,
    pub hull_damage_ratio: f32,
    pub critical_eject_warning: bool,
    pub dash_cooldown: f32,
    pub dash_remaining: f32,
    pub ground_boost: bool,
    pub(crate) boost_held: bool,
    pub(crate) air_dash: AirDash,
    pub(crate) lift_hold: f32,
    pub hop_cooldown: f32,
    pub occupied_by_pilot: bool,
    pub mobility: MobilityMultipliers,
    pub overdrive: ReactorOverdriveState,
}

/// Computed camera pose and converged weapon aim line for a piloted Tactical Frame.
#[derive(Clone, Copy, Debug)]
pub struct FrameCameraSnapshot {
    pub mode: CameraMode,
    pub position: Vec3,
    pub look_dir: Vec3,
    pub aim_point: Vec3,
    pub weapon_muzzle: Vec3,
    pub weapon_aim_dir: Vec3,
    pub clamped: bool,
}

/// Discrete state transitions emitted by Tactical Frame interaction and locomotion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameEvent {
    CoreSlotted {
        frame_id: u32,
        core: LanternCoreId,
        kind: FrameModelKind,
    },
    CoreExtracted {
        frame_id: u32,
        core: LanternCoreId,
    },
    BootRefusedNoCore {
        frame_id: u32,
        kind: FrameModelKind,
    },
    PilotEmbarked {
        frame_id: u32,
        kind: FrameModelKind,
    },
    PilotEjected {
        frame_id: u32,
        launch_velocity: Vec3,
    },
    BoostDashed {
        frame_id: u32,
    },
    ThrusterHopped {
        frame_id: u32,
    },
    CameraToggled {
        mode: CameraMode,
    },
    HullDamaged {
        frame_id: u32,
        damage: f32,
        remaining_hull: f32,
        critical: bool,
    },
    OverdriveActivated {
        frame_id: u32,
    },
    OverdriveCooled {
        frame_id: u32,
    },
}

struct MeshCollectAcc<'a> {
    buffers: &'a [gltf::buffer::Data],
    images: &'a [gltf::image::Data],
    joint_parts: &'a [FramePartKind],
    vertices: &'a mut Vec<SceneVertex>,
    indices: &'a mut Vec<u32>,
    vertex_parts: &'a mut Vec<FramePartKind>,
    bounds_min: &'a mut Vec3,
    bounds_max: &'a mut Vec3,
}

fn collect_node_positions(
    node: &gltf::Node<'_>,
    parent_world: Mat4,
    out: &mut HashMap<usize, Vec3>,
) {
    let local = Mat4::from_cols_array_2d(&node.transform().matrix());
    let world = parent_world * local;
    let (_scale, _rot, translation) = world.to_scale_rotation_translation();
    out.insert(node.index(), translation);
    for child in node.children() {
        collect_node_positions(&child, world, out);
    }
}

fn classify_vertex_part(joints: [u16; 4], weights: [f32; 4], joint_parts: &[FramePartKind]) -> FramePartKind {
    let mut scores = [0.0_f32; 8];
    for k in 0..4 {
        let w = weights[k];
        if w <= 0.0 {
            continue;
        }
        let part = joint_parts
            .get(joints[k] as usize)
            .copied()
            .unwrap_or(FramePartKind::TorsoAndLegs);
        scores[part as usize] += w;
    }
    let mut best_part = FramePartKind::TorsoAndLegs;
    let mut best_score = scores[0];
    for part in FramePartKind::ALL.into_iter().skip(1) {
        let s = scores[part as usize];
        if s > best_score {
            best_score = s;
            best_part = part;
        }
    }
    best_part
}

fn partition_rig_meshes(
    kind: FrameModelKind,
    vertices: &[SceneVertex],
    indices: &[u32],
    vertex_parts: &[FramePartKind],
    pivots: RigJointPivots,
) -> Result<[SceneMesh; 8], EngineError> {
    let mut part_verts: [Vec<SceneVertex>; 8] = std::array::from_fn(|_| Vec::new());
    let mut part_indices: [Vec<u32>; 8] = std::array::from_fn(|_| Vec::new());
    let mut remap: [HashMap<u32, u32>; 8] = std::array::from_fn(|_| HashMap::new());

    for tri in indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0], tri[1], tri[2]);
        let g0 = vertex_parts
            .get(i0 as usize)
            .copied()
            .unwrap_or(FramePartKind::TorsoAndLegs);
        let g1 = vertex_parts
            .get(i1 as usize)
            .copied()
            .unwrap_or(FramePartKind::TorsoAndLegs);
        let g2 = vertex_parts
            .get(i2 as usize)
            .copied()
            .unwrap_or(FramePartKind::TorsoAndLegs);
        let chosen = if g0 == g1 || g0 == g2 {
            g0
        } else if g1 == g2 {
            g1
        } else {
            g0
        };
        let p_idx = chosen as usize;
        let pivot = pivots.pivot_for(chosen);
        for orig_idx in [i0, i1, i2] {
            let local_idx = if let Some(&existing) = remap[p_idx].get(&orig_idx) {
                existing
            } else {
                let mut v = vertices[orig_idx as usize];
                v.position[0] -= pivot.x;
                v.position[1] -= pivot.y;
                v.position[2] -= pivot.z;
                let next = part_verts[p_idx].len() as u32;
                part_verts[p_idx].push(v);
                remap[p_idx].insert(orig_idx, next);
                next
            };
            part_indices[p_idx].push(local_idx);
        }
    }

    for part in FramePartKind::ALL {
        let p_idx = part as usize;
        if part_verts[p_idx].is_empty() || part_indices[p_idx].is_empty() {
            return Err(EngineError::Gltf(format!(
                "frame prototype {:?} produced empty sub-mesh for part {}",
                kind,
                part.label()
            )));
        }
        use FramePartKind::*;
        let sleeve = match part {
            LeftUpperArm => Some((pivots.left_elbow - pivots.left_shoulder, FrameRigDimensions::UPPER_SCALE)),
            RightUpperArm => Some((pivots.right_elbow - pivots.right_shoulder, FrameRigDimensions::UPPER_SCALE)),
            LeftForearm => Some((pivots.left_wrist - pivots.left_elbow, FrameRigDimensions::FORE_SCALE)),
            RightForearm => Some((pivots.right_wrist - pivots.right_elbow, FrameRigDimensions::FORE_SCALE)),
            _ => None,
        };
        if let Some((axis, scale)) = sleeve {
            let axis = axis.normalize_or_zero();
            for vertex in &mut part_verts[p_idx] {
                let p = Vec3::from_array(vertex.position);
                let n = Vec3::from_array(vertex.normal);
                vertex.position = (p + axis * p.dot(axis) * (scale - 1.)).to_array();
                vertex.normal = (n + axis * n.dot(axis) * (scale.recip() - 1.))
                    .normalize_or(Vec3::Y)
                    .to_array();
            }
        }
        compute_smooth_outline_normals(&mut part_verts[p_idx]);
    }

    let mut meshes_vec = Vec::with_capacity(8);
    let mut verts_iter = part_verts.into_iter();
    let mut idx_iter = part_indices.into_iter();
    for part in FramePartKind::ALL {
        meshes_vec.push(SceneMesh {
            name: format!("{}_{}", kind.short_tag(), part.label()),
            material_name: None,
            vertices: verts_iter.next().unwrap(),
            indices: idx_iter.next().unwrap(),
        });
    }
    meshes_vec
        .try_into()
        .map_err(|_| EngineError::Gltf("expected 8 frame sub-meshes".to_string()))
}

fn collect_frame_meshes(node: &gltf::Node<'_>, parent_world: Mat4, acc: &mut MeshCollectAcc<'_>) {
    let local = Mat4::from_cols_array_2d(&node.transform().matrix());
    let world = parent_world * local;
    let normal_mat = Mat3::from_mat4(world).inverse().transpose();

    if let Some(mesh) = node.mesh() {
        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let reader = primitive.reader(|buffer| Some(&acc.buffers[buffer.index()]));
            let Some(positions_iter) = reader.read_positions() else {
                continue;
            };
            let local_positions: Vec<Vec3> = positions_iter.map(Vec3::from_array).collect();
            let raw_normals: Option<Vec<Vec3>> = reader
                .read_normals()
                .map(|iter| iter.map(Vec3::from_array).collect());
            let raw_uvs: Option<Vec<[f32; 2]>> = reader
                .read_tex_coords(0)
                .map(|coords| coords.into_f32().collect());
            let raw_joints: Option<Vec<[u16; 4]>> = reader
                .read_joints(0)
                .map(|joints| joints.into_u16().collect());
            let raw_weights: Option<Vec<[f32; 4]>> = reader
                .read_weights(0)
                .map(|weights| weights.into_f32().collect());
            let prim_indices: Vec<u32> = match reader.read_indices() {
                Some(read_idx) => read_idx.into_u32().collect(),
                None => (0..local_positions.len() as u32).collect(),
            };

            let pbr = primitive.material().pbr_metallic_roughness();
            let factor = pbr.base_color_factor();
            let base_image = pbr
                .base_color_texture()
                .and_then(|info| acc.images.get(info.texture().source().index()));

            let base_vertex = acc.vertices.len() as u32;
            for (idx, &lp) in local_positions.iter().enumerate() {
                let wp = world.transform_point3(lp);
                *acc.bounds_min = acc.bounds_min.min(wp);
                *acc.bounds_max = acc.bounds_max.max(wp);
                let wn = raw_normals
                    .as_ref()
                    .and_then(|ns| ns.get(idx))
                    .map(|&n| (normal_mat * n).normalize_or(Vec3::Y))
                    .unwrap_or(Vec3::Y);
                let tex_color = match (base_image, raw_uvs.as_ref().and_then(|uvs| uvs.get(idx))) {
                    (Some(img), Some(&uv)) => sample_image_linear_rgba(img, uv),
                    _ => [1.0, 1.0, 1.0, 1.0],
                };
                let color = [
                    tex_color[0] * factor[0],
                    tex_color[1] * factor[1],
                    tex_color[2] * factor[2],
                    tex_color[3] * factor[3],
                ];
                let part = match (
                    raw_joints.as_ref().and_then(|js| js.get(idx)),
                    raw_weights.as_ref().and_then(|ws| ws.get(idx)),
                ) {
                    (Some(&j), Some(&w)) => classify_vertex_part(j, w, acc.joint_parts),
                    _ => FramePartKind::TorsoAndLegs,
                };
                acc.vertices.push(SceneVertex {
                    position: wp.to_array(),
                    normal: wn.to_array(),
                    color,
                    outline_normal: wn.to_array(),
                    uv: raw_uvs
                        .as_ref()
                        .and_then(|uvs| uvs.get(idx))
                        .copied()
                        .unwrap_or_default(),
                    material_id: 0,
                });
                acc.vertex_parts.push(part);
            }
            for index in prim_indices {
                acc.indices.push(base_vertex + index);
            }
        }
    }

    for child in node.children() {
        collect_frame_meshes(&child, world, acc);
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn sample_image_linear_rgba(img: &gltf::image::Data, uv: [f32; 2]) -> [f32; 4] {
    if img.width == 0 || img.height == 0 {
        return [1.0, 1.0, 1.0, 1.0];
    }
    let u = uv[0].rem_euclid(1.0);
    let v = uv[1].rem_euclid(1.0);
    let x = ((u * (img.width - 1) as f32).round() as usize).min(img.width as usize - 1);
    let y = ((v * (img.height - 1) as f32).round() as usize).min(img.height as usize - 1);
    let px = y * img.width as usize + x;
    let p = &img.pixels;

    let [r, g, b, a] = match img.format {
        gltf::image::Format::R8G8B8A8 => {
            let i = px * 4;
            if i + 3 < p.len() {
                [
                    p[i] as f32 / 255.0,
                    p[i + 1] as f32 / 255.0,
                    p[i + 2] as f32 / 255.0,
                    p[i + 3] as f32 / 255.0,
                ]
            } else {
                [1.0, 1.0, 1.0, 1.0]
            }
        }
        gltf::image::Format::R8G8B8 => {
            let i = px * 3;
            if i + 2 < p.len() {
                [
                    p[i] as f32 / 255.0,
                    p[i + 1] as f32 / 255.0,
                    p[i + 2] as f32 / 255.0,
                    1.0,
                ]
            } else {
                [1.0, 1.0, 1.0, 1.0]
            }
        }
        gltf::image::Format::R8 => {
            let g = p.get(px).copied().unwrap_or(255) as f32 / 255.0;
            [g, g, g, 1.0]
        }
        _ => [0.7, 0.7, 0.7, 1.0],
    };

    [
        srgb_to_linear(r),
        srgb_to_linear(g),
        srgb_to_linear(b),
        a,
    ]
}
