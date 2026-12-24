use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::frame::{BaseRigLineage, Faction, FrameModelKind, FramePartKind, FrameTuning};
use crate::variants::FrameVariantSpec;

/// Heavy handheld weapon mounted on a Tactical Frame's right arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FrameWeaponKind {
    FrameRailMusket,
    RangerScatterCarbine,
    FoundryBreachCannon,
    LonghunterHeavyRailgun,
    CrownHeavyAutocannon,
    SpectrePulseCarbine,
    AegisSiegeProjector,
    ArbalestLinearCannon,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameWeaponSpec {
    pub kind: FrameWeaponKind,
    pub display_name: String,
    pub damage: f32,
    pub fire_interval: f32,
    pub max_range: f32,
    pub automatic: bool,
}

impl FrameWeaponKind {
    pub const ALL: [Self; 8] = [
        Self::FrameRailMusket,
        Self::RangerScatterCarbine,
        Self::FoundryBreachCannon,
        Self::LonghunterHeavyRailgun,
        Self::CrownHeavyAutocannon,
        Self::SpectrePulseCarbine,
        Self::AegisSiegeProjector,
        Self::ArbalestLinearCannon,
    ];

    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "frame_rail_musket" => Some(Self::FrameRailMusket),
            "ranger_scatter_carbine" => Some(Self::RangerScatterCarbine),
            "foundry_breach_cannon" => Some(Self::FoundryBreachCannon),
            "longhunter_heavy_railgun" => Some(Self::LonghunterHeavyRailgun),
            "crown_heavy_autocannon" => Some(Self::CrownHeavyAutocannon),
            "spectre_pulse_carbine" => Some(Self::SpectrePulseCarbine),
            "aegis_siege_projector" => Some(Self::AegisSiegeProjector),
            "arbalest_linear_cannon" => Some(Self::ArbalestLinearCannon),
            _ => None,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::FrameRailMusket => "FRAME RAIL-MUSKET",
            Self::RangerScatterCarbine => "RANGER SCATTER CARBINE",
            Self::FoundryBreachCannon => "FOUNDRY BREACH CANNON",
            Self::LonghunterHeavyRailgun => "LONGHUNTER RAIL-MUSKET",
            Self::CrownHeavyAutocannon => "CROWN HEAVY AUTOCANNON",
            Self::SpectrePulseCarbine => "SPECTRE PULSE CARBINE",
            Self::AegisSiegeProjector => "AEGIS SIEGE PROJECTOR",
            Self::ArbalestLinearCannon => "ARBALEST LINEAR CANNON",
        }
    }

    pub fn spec(self) -> FrameWeaponSpec {
        match self {
            Self::FrameRailMusket => FrameWeaponSpec {
                kind: self,
                display_name: self.display_name().to_string(),
                damage: 85.0,
                fire_interval: 0.65,
                max_range: 200.0,
                automatic: false,
            },
            Self::RangerScatterCarbine => FrameWeaponSpec {
                kind: self,
                display_name: self.display_name().to_string(),
                damage: 28.0,
                fire_interval: 0.14,
                max_range: 115.0,
                automatic: true,
            },
            Self::FoundryBreachCannon => FrameWeaponSpec {
                kind: self,
                display_name: self.display_name().to_string(),
                damage: 115.0,
                fire_interval: 0.85,
                max_range: 95.0,
                automatic: false,
            },
            Self::LonghunterHeavyRailgun => FrameWeaponSpec {
                kind: self,
                display_name: self.display_name().to_string(),
                damage: 145.0,
                fire_interval: 1.20,
                max_range: 310.0,
                automatic: false,
            },
            Self::CrownHeavyAutocannon => FrameWeaponSpec {
                kind: self,
                display_name: self.display_name().to_string(),
                damage: 38.0,
                fire_interval: 0.18,
                max_range: 170.0,
                automatic: true,
            },
            Self::SpectrePulseCarbine => FrameWeaponSpec {
                kind: self,
                display_name: self.display_name().to_string(),
                damage: 30.0,
                fire_interval: 0.12,
                max_range: 130.0,
                automatic: true,
            },
            Self::AegisSiegeProjector => FrameWeaponSpec {
                kind: self,
                display_name: self.display_name().to_string(),
                damage: 120.0,
                fire_interval: 0.82,
                max_range: 105.0,
                automatic: false,
            },
            Self::ArbalestLinearCannon => FrameWeaponSpec {
                kind: self,
                display_name: self.display_name().to_string(),
                damage: 155.0,
                fire_interval: 1.15,
                max_range: 340.0,
                automatic: false,
            },
        }
    }

    pub fn faction(self) -> Faction {
        match self {
            Self::FrameRailMusket
            | Self::RangerScatterCarbine
            | Self::FoundryBreachCannon
            | Self::LonghunterHeavyRailgun => Faction::ContinentalMilitia,
            Self::CrownHeavyAutocannon
            | Self::SpectrePulseCarbine
            | Self::AegisSiegeProjector
            | Self::ArbalestLinearCannon => Faction::OrbitalCrown,
        }
    }

    pub fn default_for_chassis(kind: FrameModelKind) -> Self {
        match kind {
            FrameModelKind::Minuteman => Self::FrameRailMusket,
            FrameModelKind::RangerCourier => Self::RangerScatterCarbine,
            FrameModelKind::IronwallSapper => Self::FoundryBreachCannon,
            FrameModelKind::LonghunterRifleman => Self::LonghunterHeavyRailgun,
            FrameModelKind::Vanguard => Self::CrownHeavyAutocannon,
            FrameModelKind::Spectre => Self::SpectrePulseCarbine,
            FrameModelKind::Aegis => Self::AegisSiegeProjector,
            FrameModelKind::Arbalest => Self::ArbalestLinearCannon,
            FrameModelKind::Prototype => Self::FrameRailMusket,
        }
    }
}

/// Verified Mixamo bind-pose joint pivots (in Frame-local `-Z` forward space) for each 7m prototype.
#[derive(Clone, Copy, Debug)]
pub struct FrameRigDimensions {
    pub neck: Vec3,
    pub left_pauldron: Vec3,
    pub left_shoulder: Vec3,
    pub left_elbow: Vec3,
    pub left_wrist: Vec3,
    pub right_pauldron: Vec3,
    pub right_shoulder: Vec3,
    pub right_elbow: Vec3,
    pub right_wrist: Vec3,
}

impl FrameRigDimensions {
    pub(crate) const UPPER_SCALE: f32 = 1.09;
    pub(crate) const FORE_SCALE: f32 = 1.11;

    pub(crate) fn extend_arm(shoulder: Vec3, elbow: &mut Vec3, wrist: &mut Vec3) {
        let forearm = *wrist - *elbow;
        *elbow = shoulder + (*elbow - shoulder) * Self::UPPER_SCALE;
        *wrist = *elbow + forearm * Self::FORE_SCALE;
    }

    pub fn for_kind(kind: FrameModelKind) -> Self {
        let mut rig = match kind.base_rig() {
            BaseRigLineage::MilitiaGen2 => Self {
                neck: Vec3::new(-0.013, 5.814, 0.327),
                left_pauldron: Vec3::new(-0.207, 5.881, 0.334),
                left_shoulder: Vec3::new(-0.984, 5.881, 0.325),
                left_elbow: Vec3::new(-1.832, 5.677, 0.370),
                left_wrist: Vec3::new(-2.815, 5.677, 0.308),
                right_pauldron: Vec3::new(0.183, 5.881, 0.335),
                right_shoulder: Vec3::new(0.967, 5.881, 0.329),
                right_elbow: Vec3::new(1.916, 5.677, 0.362),
                right_wrist: Vec3::new(2.900, 5.643, 0.306),
            },
            BaseRigLineage::CrownGen4 => Self {
                neck: Vec3::new(0.008, 5.397, 0.193),
                left_pauldron: Vec3::new(-0.164, 5.364, 0.193),
                left_shoulder: Vec3::new(-0.849, 5.364, 0.217),
                left_elbow: Vec3::new(-1.607, 5.076, 0.289),
                left_wrist: Vec3::new(-2.593, 5.061, 0.216),
                right_pauldron: Vec3::new(0.173, 5.380, 0.192),
                right_shoulder: Vec3::new(0.834, 5.380, 0.220),
                right_elbow: Vec3::new(1.638, 5.076, 0.226),
                right_wrist: Vec3::new(2.623, 5.046, 0.213),
            },
        };
        // Keep the neck and shoulder sockets fixed. Extend each segment
        // along its own bind axis, shared by the skin, arm IK and grafts.
        for (shoulder, elbow, wrist) in [
            (rig.left_shoulder, &mut rig.left_elbow, &mut rig.left_wrist),
            (rig.right_shoulder, &mut rig.right_elbow, &mut rig.right_wrist),
        ] {
            Self::extend_arm(shoulder, elbow, wrist);
        }
        rig
    }

    pub fn upper_arm_len(self, side: ArmSide) -> f32 {
        match side {
            ArmSide::Left => (self.left_elbow - self.left_shoulder).length().max(0.2),
            ArmSide::Right => (self.right_elbow - self.right_shoulder).length().max(0.2),
        }
    }

    pub fn forearm_len(self, side: ArmSide) -> f32 {
        match side {
            ArmSide::Left => (self.left_wrist - self.left_elbow).length().max(0.2),
            ArmSide::Right => (self.right_wrist - self.right_elbow).length().max(0.2),
        }
    }

    pub fn shoulder_offset(self, side: ArmSide) -> Vec3 {
        match side {
            ArmSide::Left => self.left_shoulder,
            ArmSide::Right => self.right_shoulder,
        }
    }

    pub fn pauldron_offset(self, side: ArmSide) -> Vec3 {
        match side {
            ArmSide::Left => self.left_pauldron,
            ArmSide::Right => self.right_pauldron,
        }
    }
}

/// Destructible socket on a seven-meter Tactical Frame Chassis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(usize)]
pub enum LimbSocket {
    Head = 0,
    LeftArm = 1,
    RightArm = 2,
    LeftPauldron = 3,
    RightPauldron = 4,
    Core = 5,
}

impl LimbSocket {
    pub const ALL: [Self; 6] = [
        Self::Head,
        Self::LeftArm,
        Self::RightArm,
        Self::LeftPauldron,
        Self::RightPauldron,
        Self::Core,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArmSide {
    Left,
    Right,
}

impl ArmSide {
    pub fn from_socket(socket: LimbSocket) -> Option<Self> {
        match socket {
            LimbSocket::LeftArm => Some(Self::Left),
            LimbSocket::RightArm => Some(Self::Right),
            _ => None,
        }
    }

    pub fn socket(self) -> LimbSocket {
        match self {
            Self::Left => LimbSocket::LeftArm,
            Self::Right => LimbSocket::RightArm,
        }
    }

    pub fn pauldron(self) -> LimbSocket {
        match self {
            Self::Left => LimbSocket::LeftPauldron,
            Self::Right => LimbSocket::RightPauldron,
        }
    }
}

/// Independent durability, origin Chassis style, and severance status for one socket.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimbState {
    pub socket: LimbSocket,
    pub durability: f32,
    pub max_durability: f32,
    pub severed: bool,
    pub origin_kind: FrameModelKind,
}

impl LimbState {
    pub fn new(socket: LimbSocket, max_durability: f32, origin_kind: FrameModelKind) -> Self {
        let max_d = max_durability.max(1.0);
        Self {
            socket,
            durability: max_d,
            max_durability: max_d,
            severed: false,
            origin_kind,
        }
    }

    pub fn ratio(self) -> f32 {
        if self.severed {
            0.0
        } else {
            (self.durability / self.max_durability.max(1.0)).clamp(0.0, 1.0)
        }
    }

    pub fn is_intact_full(self) -> bool {
        !self.severed && self.durability >= self.max_durability - 1e-4
    }

    pub fn is_damaged_or_severed(self) -> bool {
        self.severed || self.durability < self.max_durability - 1e-4
    }
}

/// World-space articulated joint positions solved by analytic two-bone IK.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArmPoseSnapshot {
    pub shoulder: Vec3,
    pub elbow: Vec3,
    pub wrist: Vec3,
    pub aim_dir: Vec3,
}

/// Progress snapshot for an active ~1.5s magnetic Field Grafting clamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveGraftSnapshot {
    pub debris_id: u32,
    pub side: ArmSide,
    pub elapsed: f32,
    pub duration: f32,
    pub origin_kind: FrameModelKind,
}

impl ActiveGraftSnapshot {
    pub fn progress(self) -> f32 {
        (self.elapsed / self.duration.max(1e-4)).clamp(0.0, 1.0)
    }
}

/// Per-Frame combat, articulation, limb-durability, and Field Grafting snapshot.
#[derive(Clone, Copy, Debug)]
pub struct FrameCombatSnapshot {
    pub frame_id: u32,
    pub kind: FrameModelKind,
    pub position: Vec3,
    pub yaw: f32,
    pub ground_normal: Vec3,
    pub limbs: [LimbState; 6],
    pub primary_weapon: Option<FrameWeaponKind>,
    pub has_offhand_shield: bool,
    pub shield_raised: bool,
    pub optics_comms_degraded: bool,
    pub downed: bool,
    pub smoothed_aim_dir: Vec3,
    pub left_arm_pose: ArmPoseSnapshot,
    pub right_arm_pose: ArmPoseSnapshot,
    pub active_graft: Option<ActiveGraftSnapshot>,
}

impl FrameCombatSnapshot {
    pub fn new(frame_id: u32, kind: FrameModelKind, position: Vec3, yaw: f32, ft: &FrameTuning) -> Self {
        Self::build_internal(
            frame_id,
            kind,
            position,
            yaw,
            ft.head_durability,
            ft.arm_durability,
            ft.pauldron_durability,
            ft.max_hull,
            FrameWeaponKind::default_for_chassis(kind),
            true,
        )
    }

    pub fn new_from_variant(
        frame_id: u32,
        variant: &FrameVariantSpec,
        position: Vec3,
        yaw: f32,
    ) -> Self {
        Self::build_internal(
            frame_id,
            variant.kind,
            position,
            yaw,
            variant.head_durability,
            variant.arm_durability,
            variant.pauldron_durability,
            variant.max_core_armor,
            variant.primary_weapon,
            variant.has_offhand_shield,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build_internal(
        frame_id: u32,
        kind: FrameModelKind,
        position: Vec3,
        yaw: f32,
        head_durability: f32,
        arm_durability: f32,
        pauldron_durability: f32,
        core_durability: f32,
        primary_weapon: FrameWeaponKind,
        has_offhand_shield: bool,
    ) -> Self {
        let (sin_y, cos_y) = yaw.sin_cos();
        let forward = Vec3::new(-sin_y, 0.0, -cos_y);
        let right = Vec3::new(cos_y, 0.0, -sin_y);
        let dims = FrameRigDimensions::for_kind(kind);
        let l_sh = position + Quat::from_rotation_y(yaw) * dims.left_shoulder;
        let r_sh = position + Quat::from_rotation_y(yaw) * dims.right_shoulder;
        let l_len = dims.upper_arm_len(ArmSide::Left) + dims.forearm_len(ArmSide::Left);
        let r_len = dims.upper_arm_len(ArmSide::Right) + dims.forearm_len(ArmSide::Right);

        Self {
            frame_id,
            kind,
            position,
            yaw,
            ground_normal: Vec3::Y,
            limbs: [
                LimbState::new(LimbSocket::Head, head_durability, kind),
                LimbState::new(LimbSocket::LeftArm, arm_durability, kind),
                LimbState::new(LimbSocket::RightArm, arm_durability, kind),
                LimbState::new(LimbSocket::LeftPauldron, pauldron_durability, kind),
                LimbState::new(LimbSocket::RightPauldron, pauldron_durability, kind),
                LimbState::new(LimbSocket::Core, core_durability, kind),
            ],
            primary_weapon: Some(primary_weapon),
            has_offhand_shield,
            shield_raised: false,
            optics_comms_degraded: false,
            downed: false,
            smoothed_aim_dir: forward,
            left_arm_pose: ArmPoseSnapshot {
                shoulder: l_sh,
                elbow: l_sh + (-right * 0.4 + forward * 0.7 - Vec3::Y * 0.5).normalize() * dims.upper_arm_len(ArmSide::Left),
                wrist: l_sh + (-right * 0.1 + forward * 0.9).normalize() * (l_len * 0.72),
                aim_dir: forward,
            },
            right_arm_pose: ArmPoseSnapshot {
                shoulder: r_sh,
                elbow: r_sh + (forward * 0.8 - Vec3::Y * 0.3).normalize() * dims.upper_arm_len(ArmSide::Right),
                wrist: r_sh + forward * (r_len * 0.88),
                aim_dir: forward,
            },
            active_graft: None,
        }
    }

    pub fn limb(&self, socket: LimbSocket) -> LimbState {
        self.limbs[socket as usize]
    }

    pub fn limb_mut(&mut self, socket: LimbSocket) -> &mut LimbState {
        &mut self.limbs[socket as usize]
    }

    pub fn tilt_rotation(&self) -> Quat {
        Quat::from_rotation_arc(Vec3::Y, self.ground_normal.normalize_or(Vec3::Y))
            * Quat::from_rotation_y(self.yaw)
    }
}

/// Dropped heavy weapon on the ground that a healthy Frame right arm can pick up directly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DroppedFrameWeaponSnapshot {
    pub id: u32,
    pub kind: FrameWeaponKind,
    pub position: Vec3,
}

/// Physically tumbling detached limb or armor debris backed by a `rapier3d` dynamic RigidBody.
#[derive(Clone, Copy, Debug)]
pub struct SeveredLimbDebrisSnapshot {
    pub id: u32,
    pub source_frame_id: u32,
    pub origin_kind: FrameModelKind,
    pub part: FramePartKind,
    pub socket: LimbSocket,
    pub position: Vec3,
    pub rotation: Quat,
    pub linear_velocity: Vec3,
    pub angular_velocity: Vec3,
    pub salvageable_arm: Option<ArmSide>,
    pub remaining_armor: f32,
    pub max_armor: f32,
    pub mounted_weapon: Option<FrameWeaponKind>,
    pub mounted_shield: bool,
}

/// Active spark and smoke emitter anchored to a severed Chassis socket.
#[derive(Clone, Copy, Debug)]
pub struct SocketSparkSmokeSnapshot {
    pub frame_id: u32,
    pub socket: LimbSocket,
    pub local_offset: Vec3,
    pub world_pos: Vec3,
    pub age: f32,
}

/// Discrete combat, limb severance, weapon pickup, and Field Grafting events.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameCombatEvent {
    LimbDamaged {
        frame_id: u32,
        socket: LimbSocket,
        damage: f32,
        remaining: f32,
        buffered_by_pauldron: bool,
        mitigated_by_shield: bool,
    },
    LimbSevered {
        frame_id: u32,
        socket: LimbSocket,
        origin_kind: FrameModelKind,
    },
    OpticsCommsDegraded {
        frame_id: u32,
    },
    OffhandShieldLost {
        frame_id: u32,
    },
    PrimaryWeaponDropped {
        frame_id: u32,
        weapon: FrameWeaponKind,
    },
    PrimaryWeaponOffline {
        frame_id: u32,
    },
    CoreCritical {
        frame_id: u32,
    },
    FrameDowned {
        frame_id: u32,
    },
    FrameWeaponPickedUp {
        frame_id: u32,
        picked_up: FrameWeaponKind,
        dropped: Option<FrameWeaponKind>,
    },
    ArmJettisonBlocked {
        frame_id: u32,
        side: ArmSide,
    },
    FieldGraftBlockedIntactArm {
        frame_id: u32,
        side: ArmSide,
    },
    FieldGraftStarted {
        frame_id: u32,
        debris_id: u32,
        side: ArmSide,
    },
    FieldGraftCompleted {
        frame_id: u32,
        side: ArmSide,
        origin_kind: FrameModelKind,
        restored_armor: f32,
        weapon: Option<FrameWeaponKind>,
        shield: bool,
    },
}

/// Local-space OBB center and half-extents for per-limb hitscan raycasts against a 7m Frame.
pub fn limb_local_bounds(kind: FrameModelKind, socket: LimbSocket) -> (Vec3, Vec3) {
    let dims = FrameRigDimensions::for_kind(kind);
    match socket {
        LimbSocket::Head => (dims.neck + Vec3::new(0.0, 0.55, -0.05), Vec3::new(0.55, 0.58, 0.58)),
        LimbSocket::LeftPauldron => (dims.left_pauldron + Vec3::new(-0.48, 0.20, 0.0), Vec3::new(0.62, 0.55, 0.72)),
        LimbSocket::RightPauldron => (dims.right_pauldron + Vec3::new(0.48, 0.20, 0.0), Vec3::new(0.62, 0.55, 0.72)),
        LimbSocket::LeftArm => (dims.left_elbow, Vec3::new(1.10, 0.55, 0.58)),
        LimbSocket::RightArm => (dims.right_elbow, Vec3::new(1.10, 0.55, 0.58)),
        LimbSocket::Core => (Vec3::new(0.0, 4.35, 0.05), Vec3::new(0.95, 1.15, 0.88)),
    }
}

/// Local-space socket anchor used for spark/smoke emitters and debris spawns.
pub fn socket_local_offset(kind: FrameModelKind, socket: LimbSocket) -> Vec3 {
    let dims = FrameRigDimensions::for_kind(kind);
    match socket {
        LimbSocket::Head => dims.neck,
        LimbSocket::LeftPauldron => dims.left_pauldron,
        LimbSocket::RightPauldron => dims.right_pauldron,
        LimbSocket::LeftArm => dims.left_shoulder,
        LimbSocket::RightArm => dims.right_shoulder,
        LimbSocket::Core => Vec3::new(0.0, 4.45, -0.55),
    }
}

/// Closed-form analytic law-of-cosines two-bone IK solver.
/// Returns `(elbow_pos, wrist_pos)` with clamped reach and cosine arguments to guarantee finite output.
pub fn solve_two_bone_ik(
    root: Vec3,
    target: Vec3,
    pole_dir: Vec3,
    len1: f32,
    len2: f32,
) -> (Vec3, Vec3) {
    let l1 = len1.max(0.05);
    let l2 = len2.max(0.05);
    let min_reach = (l1 - l2).abs() + 1e-3;
    let max_reach = (l1 + l2) - 1e-3;
    let to_target = target - root;
    let raw_dist = to_target.length();
    let dir = if raw_dist > 1e-4 {
        to_target / raw_dist
    } else {
        Vec3::NEG_Z
    };
    let d = raw_dist.clamp(min_reach, max_reach);

    let cos_alpha = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
    let sin_alpha = (1.0 - cos_alpha * cos_alpha).max(0.0).sqrt();

    let bend_raw = pole_dir - dir * pole_dir.dot(dir);
    let bend_axis = if bend_raw.length_squared() > 1e-5 {
        bend_raw.normalize()
    } else {
        let fallback = if dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
        dir.cross(fallback).normalize_or(Vec3::X)
    };

    let elbow = root + dir * (l1 * cos_alpha) + bend_axis * (l1 * sin_alpha);
    let wrist = root + dir * d;
    (elbow, wrist)
}
