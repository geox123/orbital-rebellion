use std::collections::HashMap;

use glam::{Quat, Vec3};
use hecs::{Entity, World};
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
use rapier3d::parry::query::DefaultQueryDispatcher;
use rapier3d::prelude::*;

use crate::EngineError;
use crate::combat::{
    CombatEvent, DUMMY_HALF_EXTENTS, DroppedWeaponSnapshot, DummySnapshot, PICKUP_INTERACT_RANGE,
    ShotContact, TRACER_LIFETIME_SEC, TracerSnapshot, WeaponCatalog, WeaponKind, WeaponSpec,
    WeaponState, ray_aabb_toi,
};
use crate::frame::{
    CameraMode, ChassisPowerState, Faction, FrameCameraSnapshot, FrameEvent, FrameModelKind,
    FramePartKind, FrameSnapshot, FrameTuning, LanternCoreId,
};
use crate::frame_combat::{
    ActiveGraftSnapshot, ArmPoseSnapshot, ArmSide, DroppedFrameWeaponSnapshot, FrameCombatEvent,
    FrameCombatSnapshot, FrameRigDimensions, FrameWeaponKind, LimbSocket,
    SeveredLimbDebrisSnapshot, SocketSparkSmokeSnapshot, limb_local_bounds, socket_local_offset,
    solve_two_bone_ik,
};
use crate::knox::{
    KNOX_DAMAGE_MULTIPLIER, KNOX_FIRE_RANGE, KNOX_FLANK_MIN_Y, KNOX_MIN_FIRE_INTERVAL,
    KNOX_SHIELD_DAMAGE_RATIO, KNOX_YAW_TURN_RATE, KnoxBarkCatalog, KnoxBarkEvent, KnoxBarkTrigger,
    KnoxCoreState, KnoxEvent, KnoxPosture, KnoxRuntime, KnoxSnapshot,
};
use crate::nav::DualScaleNavMaps;
use crate::scene::SpawnerUnitKind;
use crate::skirmish::{
    BOT_FRAME_FIRE_INTERVAL_SEC, BOT_FRAME_REPATH_SEC, BotFrameState, FRAME_TICKET_COST,
    MatchOutcome, PILOT_MAX_HEALTH, SectorDirector, SkirmishConfig, SkirmishEvent,
    SkirmishSnapshot, TacticalCommand,
};
use crate::traversal::{
    MantleMotion, TraversalState, find_best_grapple_anchor, has_headroom_to_stand, look_direction,
    probe_ledge_mantle, probe_wall_run, sample_ground_normal, step_slide_velocity,
    wall_kick_velocity, wall_run_tangent,
};
use crate::variants::FrameVariantCatalog;
use crate::{ColliderSpec, GrappleAnchor, PilotTuning, SectorScene};

mod companion;
mod drive;
pub(crate) use companion::KnoxContact;
mod cover;
mod infantry;
pub(crate) use infantry::{Detour, Escort, Flank};
mod melee;
mod orders;
pub use orders::{SquadAction, SquadReport};
mod routing;
mod tactics;
pub(crate) use tactics::{Evasion, Formation, Overwatch};

pub use cover::BrokenCover;
pub use melee::{MeleeHit, MeleeKind, MeleePose};

pub const FIXED_DT: f32 = 1.0 / 60.0;
const MAX_PITCH_RAD: f32 = 1.50; // ~86 degrees
const AIR_ACCEL: f32 = 10.0;
const SLIDE_COOLDOWN_SEC: f32 = 0.35;
const WALL_RUN_MIN_CLEARANCE: f32 = 0.20;
const GRAPPLE_MAX_DURATION_SEC: f32 = 2.2;
const GROUP_ENVIRONMENT: Group = Group::GROUP_1;
const GROUP_DEBRIS: Group = Group::GROUP_3;

#[derive(Clone, Copy, Debug, Default)]
pub struct PilotInput {
    pub move_forward: f32,
    pub move_right: f32,
    pub sprint: bool,
    /// Latches a fresh Frame dash press between fixed ticks, even if Shift is released.
    pub dash_pressed: bool,
    pub jump: bool,
    pub crouch: bool,
    pub grapple: bool,
    pub fire: bool,
    pub reload: bool,
    pub interact: bool,
    pub eject: bool,
    pub toggle_camera: bool,
    pub extract_core: bool,
    pub shield_block: bool,
    pub graft: bool,
    pub jettison_arm: Option<ArmSide>,
    pub knox_posture: Option<KnoxPosture>,
    pub cycle_knox_posture: bool,
    pub activate_overdrive: bool,
    pub look_delta_x: f32,
    pub look_delta_y: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct PilotSnapshot {
    pub position: Vec3,
    pub eye_position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub grounded: bool,
    pub sprinting: bool,
    pub traversal: TraversalState,
    pub double_jump_available: bool,
    pub grapple_target: Option<Vec3>,
    pub weapon: WeaponState,
    pub recoil_pitch_offset: f32,
    pub slide_ready: bool,
    pub active_frame_id: Option<u32>,
    pub has_lantern_core: bool,
    pub camera_mode: CameraMode,
    pub tick: u64,
}

#[derive(Clone, Copy)]
struct PilotComponent {
    feet_pos: Vec3,
    velocity: Vec3,
    yaw: f32,
    pitch: f32,
    roll: f32,
    eye_offset_y: f32,
    grounded: bool,
    sprinting: bool,
    traversal: TraversalState,
    slide_cooldown: f32,
    double_jump_available: bool,
    wall_run_timer: f32,
    last_kicked_wall_normal: Option<Vec3>,
    mantle: Option<MantleMotion>,
    grapple_timer: f32,
    weapon: WeaponState,
    recoil_pitch_offset: f32,
    fire_held_last_tick: bool,
    graft_held_last_tick: bool,
    active_frame_id: Option<u32>,
    carried_core: Option<LanternCoreId>,
    camera_mode: CameraMode,
}

pub struct HeadlessSimulation {
    ecs: World,
    pilot_entity: Entity,
    physics: PhysicsWorld,
    static_colliders: Vec<ColliderHandle>,
    cover: cover::Cover,
    melee: melee::MeleeState,
    grapple_anchors: Vec<GrappleAnchor>,
    dummies: Vec<DummySnapshot>,
    dropped_weapons: Vec<DroppedWeaponSnapshot>,
    tracers: Vec<TracerSnapshot>,
    events: Vec<CombatEvent>,
    frames: Vec<FrameSnapshot>,
    frame_combats: Vec<FrameCombatSnapshot>,
    frame_events: Vec<FrameEvent>,
    frame_combat_events: Vec<FrameCombatEvent>,
    dropped_frame_weapons: Vec<DroppedFrameWeaponSnapshot>,
    severed_debris: Vec<SeveredLimbDebrisSnapshot>,
    debris_bodies: HashMap<u32, RigidBodyHandle>,
    socket_hazards: Vec<SocketSparkSmokeSnapshot>,
    next_frame_weapon_id: u32,
    next_debris_id: u32,
    nav_maps: Option<DualScaleNavMaps>,
    obstacles: routing::Obstacles,
    autonomous_routes: HashMap<u32, routing::FrameRoute>,
    knox: KnoxRuntime,
    knox_barks: KnoxBarkCatalog,
    knox_events: Vec<KnoxEvent>,
    knox_bark_events: Vec<KnoxBarkEvent>,
    knox_fire_cooldown: f32,
    skirmish: Option<SectorDirector>,
    skirmish_events: Vec<SkirmishEvent>,
    story_irreplaceable_frame_id: Option<u32>,
    finale_sacrifice_protected: bool,
    story_events: Vec<crate::story::StoryEvent>,
    finale: Option<crate::finale::StarFortFinaleDirector>,
    finale_events: Vec<crate::finale::FinaleEvent>,
    weapons: WeaponCatalog,
    controller: KinematicCharacterController,
    frame_controller: KinematicCharacterController,
    tuning: PilotTuning,
    frame_tuning: FrameTuning,
    frame_variants: FrameVariantCatalog,
    spawn_pos: Vec3,
    spawn_yaw: f32,
    tick: u64,
}

impl HeadlessSimulation {
    pub fn new(scene: &SectorScene, tuning: PilotTuning) -> Self {
        Self::with_catalogs(scene, tuning, WeaponCatalog::default(), FrameTuning::default())
    }

    pub fn with_weapons(scene: &SectorScene, tuning: PilotTuning, weapons: WeaponCatalog) -> Self {
        Self::with_catalogs(scene, tuning, weapons, FrameTuning::default())
    }

    pub fn with_frame_tuning(
        scene: &SectorScene,
        tuning: PilotTuning,
        frame_tuning: FrameTuning,
    ) -> Self {
        Self::with_catalogs(scene, tuning, WeaponCatalog::default(), frame_tuning)
    }

    pub fn with_catalogs(
        scene: &SectorScene,
        tuning: PilotTuning,
        weapons: WeaponCatalog,
        frame_tuning: FrameTuning,
    ) -> Self {
        Self::with_all_catalogs(
            scene,
            tuning,
            weapons,
            frame_tuning,
            FrameVariantCatalog::default(),
        )
    }

    pub fn with_all_catalogs(
        scene: &SectorScene,
        tuning: PilotTuning,
        weapons: WeaponCatalog,
        frame_tuning: FrameTuning,
        frame_variants: FrameVariantCatalog,
    ) -> Self {
        let starting_weapon = WeaponState::from_spec(weapons.spec(WeaponKind::M76MinutemanRifle));
        let mut ecs = World::new();
        let pilot_entity = ecs.spawn((PilotComponent {
            feet_pos: scene.pilot_spawn,
            velocity: Vec3::ZERO,
            yaw: scene.pilot_spawn_yaw,
            pitch: 0.0,
            roll: 0.0,
            eye_offset_y: tuning.eye_height,
            grounded: false,
            sprinting: false,
            traversal: TraversalState::Airborne,
            slide_cooldown: 0.0,
            double_jump_available: true,
            wall_run_timer: 0.0,
            last_kicked_wall_normal: None,
            mantle: None,
            grapple_timer: 0.0,
            weapon: starting_weapon,
            recoil_pitch_offset: 0.0,
            fire_held_last_tick: false,
            graft_held_last_tick: false,
            active_frame_id: None,
            carried_core: Some(LanternCoreId(1)),
            camera_mode: CameraMode::ThirdPersonChase,
        },));

        let mut physics = PhysicsWorld::new();
        physics.gravity = Vector::new(0.0, -tuning.gravity, 0.0);

        let controller = KinematicCharacterController {
            offset: CharacterLength::Absolute(0.02),
            slide: true,
            autostep: Some(CharacterAutostep {
                max_height: CharacterLength::Absolute(0.32),
                min_width: CharacterLength::Absolute(0.25),
                include_dynamic_bodies: false,
            }),
            max_slope_climb_angle: 50.0_f32.to_radians(),
            min_slope_slide_angle: 55.0_f32.to_radians(),
            snap_to_ground: Some(CharacterLength::Absolute(0.35)),
            ..KinematicCharacterController::default()
        };

        let frame_controller = KinematicCharacterController {
            offset: CharacterLength::Absolute(0.04),
            slide: true,
            autostep: Some(CharacterAutostep {
                max_height: CharacterLength::Absolute(routing::FRAME_STEP),
                min_width: CharacterLength::Absolute(0.45),
                include_dynamic_bodies: false,
            }),
            max_slope_climb_angle: 38.0_f32.to_radians(),
            min_slope_slide_angle: 42.0_f32.to_radians(),
            snap_to_ground: Some(CharacterLength::Absolute(0.45)),
            ..KinematicCharacterController::default()
        };

        let mut sim = Self {
            ecs,
            pilot_entity,
            physics,
            static_colliders: Vec::new(),
            cover: cover::Cover::default(),
            melee: melee::MeleeState::default(),
            grapple_anchors: scene.grapple_anchors.clone(),
            dummies: Vec::new(),
            dropped_weapons: Vec::new(),
            tracers: Vec::new(),
            events: Vec::new(),
            frames: Vec::new(),
            frame_combats: Vec::new(),
            frame_events: Vec::new(),
            frame_combat_events: Vec::new(),
            dropped_frame_weapons: Vec::new(),
            severed_debris: Vec::new(),
            debris_bodies: HashMap::new(),
            socket_hazards: Vec::new(),
            next_frame_weapon_id: 1,
            next_debris_id: 1,
            nav_maps: None,
            obstacles: routing::Obstacles::default(),
            autonomous_routes: HashMap::new(),
            knox: KnoxRuntime::new(Some(LanternCoreId(1))),
            knox_barks: KnoxBarkCatalog::default(),
            knox_events: Vec::new(),
            knox_bark_events: Vec::new(),
            knox_fire_cooldown: 0.0,
            skirmish: None,
            skirmish_events: Vec::new(),
            story_irreplaceable_frame_id: None,
            finale_sacrifice_protected: false,
            story_events: Vec::new(),
            finale: None,
            finale_events: Vec::new(),
            weapons,
            controller,
            frame_controller,
            tuning,
            frame_tuning,
            frame_variants,
            spawn_pos: scene.pilot_spawn,
            spawn_yaw: scene.pilot_spawn_yaw,
            tick: 0,
        };
        sim.rebuild_scene_colliders(scene);
        sim.spawn_scene_entities(scene);
        sim
    }

    pub fn with_nav_maps(mut self, nav: DualScaleNavMaps) -> Self {
        self.nav_maps = Some(nav);
        self
    }

    pub fn with_frame_variants(mut self, variants: FrameVariantCatalog) -> Self {
        self.frame_variants = variants;
        self.reapply_variant_specs_to_frames();
        self
    }

    pub fn frame_variants(&self) -> &FrameVariantCatalog {
        &self.frame_variants
    }

    pub fn update_frame_variants(&mut self, variants: FrameVariantCatalog) {
        self.frame_variants = variants;
        self.reapply_variant_specs_to_frames();
    }

    fn reapply_variant_specs_to_frames(&mut self) {
        let crit_ratio = self.frame_tuning.critical_hull_ratio;
        for (i, frame) in self.frames.iter_mut().enumerate() {
            let variant = self.frame_variants.spec(frame.kind);
            let ratio = (frame.hull / frame.max_hull.max(1.0)).clamp(0.0, 1.0);
            frame.max_hull = variant.max_core_armor.max(1.0);
            frame.hull = frame.max_hull * ratio;
            sync_frame_hull_ratios(frame, crit_ratio);
            if let Some(combat) = self.frame_combats.get_mut(i) {
                for (socket, new_max) in [
                    (LimbSocket::Core, variant.max_core_armor),
                    (LimbSocket::Head, variant.head_durability),
                    (LimbSocket::LeftArm, variant.arm_durability),
                    (LimbSocket::RightArm, variant.arm_durability),
                    (LimbSocket::LeftPauldron, variant.pauldron_durability),
                    (LimbSocket::RightPauldron, variant.pauldron_durability),
                ] {
                    let limb = combat.limb_mut(socket);
                    if limb.origin_kind == frame.kind {
                        let limb_ratio = limb.ratio();
                        limb.max_durability = new_max.max(1.0);
                        limb.durability = if limb.severed {
                            0.0
                        } else {
                            limb.max_durability * limb_ratio
                        };
                    }
                }
            }
        }
    }

    fn build_frame_pair(
        &self,
        id: u32,
        kind: FrameModelKind,
        position: Vec3,
        yaw: f32,
    ) -> (FrameSnapshot, FrameCombatSnapshot) {
        let variant = self.frame_variants.spec(kind);
        let snap = FrameSnapshot {
            id,
            kind,
            position,
            velocity: Vec3::ZERO,
            yaw,
            grounded: true,
            power: ChassisPowerState::Inert,
            hull: variant.max_core_armor,
            max_hull: variant.max_core_armor,
            hull_damage_ratio: 0.0,
            critical_eject_warning: false,
            dash_cooldown: 0.0,
            dash_remaining: 0.0,
            ground_boost: false,
            boost_held: false,
            air_dash: crate::frame::AirDash::Ready,
            lift_hold: 0.,
            hop_cooldown: 0.0,
            occupied_by_pilot: false,
            mobility: crate::frame::MobilityMultipliers::default(),
            overdrive: crate::frame::ReactorOverdriveState::default(),
        };
        let combat = FrameCombatSnapshot::new_from_variant(id, variant, position, yaw);
        (snap, combat)
    }

    /// Applies a persistent Barn Hangar `ChassisLoadout` directly onto a deployed Frame.
    pub fn apply_chassis_loadout(
        &mut self,
        frame_id: u32,
        loadout: &crate::hangar::ChassisLoadout,
    ) -> Result<(), EngineError> {
        let Some(idx) = self.frames.iter().position(|f| f.id == frame_id) else {
            return Err(EngineError::NotFound(format!("frame {frame_id}")));
        };
        let mods = loadout.reactor.modifiers();
        let (core_dur, max_core) =
            loadout.effective_socket_durability(loadout.socket(LimbSocket::Core));
        let core_dur = core_dur.clamp(0.0, max_core);

        let frame = &mut self.frames[idx];
        frame.kind = loadout.base_kind;
        frame.max_hull = max_core;
        frame.hull = core_dur;
        frame.hull_damage_ratio = (1.0 - core_dur / max_core.max(1.0)).clamp(0.0, 1.0);
        frame.critical_eject_warning =
            core_dur <= max_core * self.frame_tuning.critical_hull_ratio;
        frame.mobility = crate::frame::MobilityMultipliers {
            walk: mods.walk_speed_mult,
            dash: mods.dash_speed_mult,
            dash_cooldown: mods.dash_cooldown_mult,
        };

        let combat = &mut self.frame_combats[idx];
        combat.kind = loadout.base_kind;
        combat.downed = false;
        combat.primary_weapon = Some(loadout.primary_weapon);
        let left_spec = self
            .frame_variants
            .spec(loadout.socket(LimbSocket::LeftArm).origin_kind);
        combat.has_offhand_shield = left_spec.has_offhand_shield;

        for cfg in loadout.sockets {
            let (dur, max_d) = loadout.effective_socket_durability(cfg);
            let dur = dur.clamp(0.0, max_d);
            let limb = combat.limb_mut(cfg.socket);
            limb.origin_kind = cfg.origin_kind;
            limb.max_durability = max_d;
            limb.durability = dur;
            limb.severed = dur <= 0.0;
        }
        combat.optics_comms_degraded = combat.limb(LimbSocket::Head).severed;
        Ok(())
    }

    /// Spawns a new inert 7m Tactical Frame Chassis of any shared-lineage variant and returns its ID.
    pub fn spawn_frame(&mut self, kind: FrameModelKind, position: Vec3, yaw: f32) -> u32 {
        let id = self.frames.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let (snap, combat) = self.build_frame_pair(id, kind, position, yaw);
        self.frames.push(snap);
        self.frame_combats.push(combat);
        id
    }

    /// Inserts or updates a remote-authoritative Frame Chassis and its combat/limb state
    /// so clients render dynamically spawned starting and rejoined Chassis accurately.
    pub fn sync_remote_frame_snapshot(&mut self, nf: &crate::net::FrameNetState) {
        let pos = Vec3::from_array(nf.position);
        let power = nf
            .power_core
            .map_or(ChassisPowerState::Inert, |core| {
                ChassisPowerState::Powered { core }
            });
        let idx = match self.frames.iter().position(|f| f.id == nf.id) {
            Some(i) => i,
            None => {
                let (snap, combat) = self.build_frame_pair(nf.id, nf.kind, pos, nf.yaw);
                self.frames.push(snap);
                self.frame_combats.push(combat);
                self.frames.len() - 1
            }
        };

        let frame = &mut self.frames[idx];
        let kind_changed = frame.kind != nf.kind;
        frame.kind = nf.kind;
        frame.position = pos;
        frame.yaw = nf.yaw;
        frame.power = power;
        frame.max_hull = nf.max_core_armor.max(1.0);
        frame.hull = nf.core_armor.clamp(0.0, frame.max_hull);
        sync_frame_hull_ratios(frame, self.frame_tuning.critical_hull_ratio);

        let combat = &mut self.frame_combats[idx];
        if kind_changed {
            let variant = self.frame_variants.spec(nf.kind);
            *combat = FrameCombatSnapshot::new_from_variant(nf.id, variant, pos, nf.yaw);
        } else {
            combat.position = pos;
            combat.yaw = nf.yaw;
            let dims = FrameRigDimensions::for_kind(combat.kind);
            let rot = Quat::from_rotation_y(nf.yaw);
            let (sin_y, cos_y) = nf.yaw.sin_cos();
            let forward = Vec3::new(-sin_y, 0.0, -cos_y);
            let right = Vec3::new(cos_y, 0.0, -sin_y);
            let l_sh = pos + rot * dims.left_shoulder;
            let r_sh = pos + rot * dims.right_shoulder;
            let l_len = dims.upper_arm_len(ArmSide::Left) + dims.forearm_len(ArmSide::Left);
            let r_len = dims.upper_arm_len(ArmSide::Right) + dims.forearm_len(ArmSide::Right);
            combat.smoothed_aim_dir = forward;
            combat.left_arm_pose = ArmPoseSnapshot {
                shoulder: l_sh,
                elbow: l_sh
                    + (-right * 0.4 + forward * 0.7 - Vec3::Y * 0.5).normalize()
                        * dims.upper_arm_len(ArmSide::Left),
                wrist: l_sh + (-right * 0.1 + forward * 0.9).normalize() * (l_len * 0.72),
                aim_dir: forward,
            };
            combat.right_arm_pose = ArmPoseSnapshot {
                shoulder: r_sh,
                elbow: r_sh
                    + (forward * 0.8 - Vec3::Y * 0.3).normalize()
                        * dims.upper_arm_len(ArmSide::Right),
                wrist: r_sh + forward * (r_len * 0.88),
                aim_dir: forward,
            };
        }

        combat.downed = nf.downed;
        for s in LimbSocket::ALL {
            let severed = (nf.severed_mask & (1 << (s as u8))) != 0;
            let limb = combat.limb_mut(s);
            limb.severed = severed;
            if severed {
                limb.durability = 0.0;
            }
        }
        let left_origin = nf.grafted_left_origin.unwrap_or(nf.kind);
        let right_origin = nf.grafted_right_origin.unwrap_or(nf.kind);
        combat.limb_mut(LimbSocket::LeftArm).origin_kind = left_origin;
        combat.limb_mut(LimbSocket::RightArm).origin_kind = right_origin;
        combat.has_offhand_shield = self.frame_variants.spec(left_origin).has_offhand_shield;
        combat.optics_comms_degraded = combat.limb(LimbSocket::Head).severed;
    }

    pub fn set_story_irreplaceable_frame(&mut self, frame_id: Option<u32>) {
        self.story_irreplaceable_frame_id = frame_id;
    }

    pub fn set_finale_sacrifice_protected(&mut self, protected: bool) {
        self.finale_sacrifice_protected = protected;
    }

    pub fn drain_story_events(&mut self) -> Vec<crate::story::StoryEvent> {
        std::mem::take(&mut self.story_events)
    }

    pub fn enable_star_fort_finale(
        &mut self,
        proto_frame_id: u32,
        config: crate::finale::FinaleConfig,
    ) {
        self.story_irreplaceable_frame_id = Some(proto_frame_id);
        self.finale_sacrifice_protected = false;
        self.finale = Some(crate::finale::StarFortFinaleDirector::new(
            proto_frame_id,
            config,
        ));
    }

    pub fn finale_snapshot(&self) -> Option<crate::finale::FinaleSnapshot> {
        self.finale.as_ref().map(|d| d.snapshot())
    }

    pub fn drain_finale_events(&mut self) -> Vec<crate::finale::FinaleEvent> {
        std::mem::take(&mut self.finale_events)
    }

    fn step_finale(&mut self, dt: f32) {
        let Some(mut director) = self.finale.take() else {
            return;
        };
        let fid = director.prototype_frame_id;
        let actions = director.advance(dt, &mut self.finale_events);
        if actions.protect_sacrifice {
            self.finale_sacrifice_protected = true;
        }
        if let Some(landing) = actions.launch_pilot_to {
            self.launch_pilot_for_finale(fid, landing);
        }
        if actions.detach_head_and_left_arm {
            self.detach_finale_sacrifice_sockets(fid);
        }
        if actions.lock_right_arm_vertical {
            self.lock_frame_right_arm_vertical(fid);
        }
        if actions.fire_skyward_beam {
            self.fire_finale_skyward_beam(&mut director, fid);
        }
        self.finale = Some(director);
    }

    fn launch_pilot_for_finale(&mut self, fid: u32, landing: Vec3) {
        if let Ok(mut pilot) = self.ecs.get::<&mut PilotComponent>(self.pilot_entity) {
            pilot.active_frame_id = None;
            pilot.feet_pos = landing;
            pilot.velocity = Vec3::new(0.0, 2.0, 0.0);
            pilot.grounded = false;
            pilot.traversal = TraversalState::Airborne;
        }
        if let Some(idx) = self.frames.iter().position(|f| f.id == fid) {
            self.frames[idx].occupied_by_pilot = false;
            self.frames[idx].position = crate::finale::BASTION_PEDESTAL_POS;
            self.frames[idx].velocity = Vec3::ZERO;
            self.frames[idx].yaw = 0.0;
            self.frame_combats[idx].position = crate::finale::BASTION_PEDESTAL_POS;
            self.frame_combats[idx].yaw = 0.0;
        }
    }

    fn detach_finale_sacrifice_sockets(&mut self, fid: u32) {
        let Some(idx) = self.frames.iter().position(|f| f.id == fid) else {
            return;
        };
        for sock in [LimbSocket::Head, LimbSocket::LeftArm] {
            if !self.frame_combats[idx].limb(sock).severed {
                self.damage_frame_limb(fid, sock, crate::finale::FORCE_SEVER_DAMAGE);
            }
        }
    }

    fn lock_frame_right_arm_vertical(&mut self, fid: u32) {
        let Some(idx) = self.frames.iter().position(|f| f.id == fid) else {
            return;
        };
        let combat = &mut self.frame_combats[idx];
        let dims = FrameRigDimensions::for_kind(combat.kind);
        let right_dims =
            FrameRigDimensions::for_kind(combat.limb(LimbSocket::RightArm).origin_kind);
        let tilt_rot = combat.tilt_rotation();
        let shoulder = combat.position + tilt_rot * dims.right_shoulder;
        let l1 = right_dims.upper_arm_len(ArmSide::Right);
        let l2 = right_dims.forearm_len(ArmSide::Right);
        let target = shoulder + Vec3::Y * ((l1 + l2) * 0.96);
        let (elbow, wrist) =
            solve_two_bone_ik(shoulder, target, Vec3::NEG_Z * 0.25 + Vec3::X * 0.25, l1, l2);
        combat.smoothed_aim_dir = Vec3::Y;
        combat.right_arm_pose = ArmPoseSnapshot {
            shoulder,
            elbow,
            wrist,
            aim_dir: Vec3::Y,
        };
    }

    fn fire_finale_skyward_beam(&mut self, director: &mut crate::finale::StarFortFinaleDirector, fid: u32) {
        let Some(idx) = self.frames.iter().position(|f| f.id == fid) else {
            return;
        };
        let origin = self.frame_combats[idx].right_arm_pose.wrist;
        let apex = origin + Vec3::Y * crate::finale::SKYWARD_BEAM_HEIGHT_M;
        director.active_skyward_beam = Some(crate::finale::SkywardBeamSnapshot {
            origin,
            apex,
            intensity: 1.0,
        });
        self.finale_events
            .push(crate::finale::FinaleEvent::LastShootingFired {
                frame_id: fid,
                origin,
                apex,
            });
    }

    pub fn set_nav_maps(&mut self, nav: DualScaleNavMaps) {
        self.nav_maps = Some(nav);
        self.knox.clear_nav_state();
    }

    pub fn update_knox_barks(&mut self, barks: KnoxBarkCatalog) {
        self.knox_barks = barks;
    }

    pub fn knox_snapshot(&self) -> KnoxSnapshot {
        self.knox.snapshot()
    }

    /// Enables combined-arms skirmish mode (`[A]/[B]/[C]` capture zones, ticket bleed, ~40 Infantry,
    /// and 4–8 active hero Tactical Frames) using spawner metadata from `scene`.
    pub fn enable_skirmish(&mut self, scene: &SectorScene, config: SkirmishConfig) {
        let mut director = SectorDirector::from_scene(scene, config);
        self.ground_infantry_spawns(&mut director);
        for sp in &scene.unit_spawners {
            if let SpawnerUnitKind::Frame(kind) = sp.unit {
                let frame_id = self.spawn_frame(kind, sp.position, sp.yaw);
                if let Some(f) = self.frames.iter_mut().find(|f| f.id == frame_id) {
                    f.power = ChassisPowerState::Powered {
                        core: LanternCoreId(100 + frame_id),
                    };
                }
                let objective =
                    crate::scene::CapturePointId::ALL[director.bot_frames.len() % 3];
                director.bot_frames.push(BotFrameState {
                    frame_id,
                    faction: sp.faction,
                    kind,
                    objective,
                    fire_cooldown: 0.5,
                    evasion: Evasion::default(),
                    overwatch: None,
                    escort: Escort::default(),
                    reassigned: None,
                    coordination: Formation::default(),
                    path: Vec::new(),
                    path_timer: 0.0,
                });
            }
        }
        self.skirmish = Some(director);
        self.skirmish_events.clear();
    }

    pub fn skirmish_snapshot(&self) -> Option<SkirmishSnapshot> {
        let director = self.skirmish.as_ref()?;
        let active_hero_frames = director
            .bot_frames
            .iter()
            .filter(|bf| {
                self.frames
                    .iter()
                    .position(|f| f.id == bf.frame_id)
                    .is_some_and(|i| !self.frame_combats[i].downed)
            })
            .count();
        let abandoned = self
            .frames
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                (!f.occupied_by_pilot
                    && !self.frame_combats[i].downed
                    && matches!(f.power, ChassisPowerState::Inert))
                .then_some(f.id)
            })
            .collect();
        Some(director.snapshot(active_hero_frames, abandoned))
    }

    pub fn drain_skirmish_events(&mut self) -> Vec<SkirmishEvent> {
        std::mem::take(&mut self.skirmish_events)
    }

    pub fn set_extra_pilots(&mut self, pilots: &[(Vec3, Faction)]) {
        if let Some(director) = &mut self.skirmish {
            director.multiplayer_managed = true;
            director.extra_pilots.clear();
            director.extra_pilots.extend_from_slice(pilots);
        }
    }

    pub fn set_frame_owner_faction(&mut self, frame_id: u32, faction: Option<Faction>) {
        if let Some(director) = &mut self.skirmish {
            match faction {
                Some(f) => {
                    director.frame_owner_factions.insert(frame_id, f);
                }
                None => {
                    director.frame_owner_factions.remove(&frame_id);
                }
            }
        }
    }

    pub fn frame_owner_faction(&self, frame_id: u32) -> Option<Faction> {
        let director = self.skirmish.as_ref()?;
        // A captured Chassis follows its current Pilot or Knox, even while
        // the original spawner still reserves its place in the formation.
        if !director.multiplayer_managed && self.knox_controls_frame(frame_id) {
            return Some(director.config.pilot_faction);
        }
        director
            .frame_owner_factions
            .get(&frame_id)
            .copied()
            .or_else(|| {
                director
                    .bot_frames
                    .iter()
                    .find(|bf| bf.frame_id == frame_id)
                    .map(|bf| bf.faction)
            })
            .or_else(|| self.knox_controls_frame(frame_id).then_some(director.config.pilot_faction))
    }

    pub fn deduct_faction_tickets(&mut self, faction: Faction, amount: f32) {
        if let Some(director) = &mut self.skirmish {
            director.deduct_tickets(faction, amount);
        }
    }

    pub fn set_frame_shield_raised(&mut self, frame_id: u32, raised: bool) {
        if let Some(idx) = self.frames.iter().position(|f| f.id == frame_id) {
            let combat = &mut self.frame_combats[idx];
            combat.shield_raised = raised
                && !combat.downed
                && combat.has_offhand_shield
                && !combat.limb(LimbSocket::LeftArm).severed;
        }
    }

    pub fn cancel_frame_graft(&mut self, frame_id: u32) {
        if let Some(idx) = self.frames.iter().position(|f| f.id == frame_id) {
            self.frame_combats[idx].active_graft = None;
        }
    }

    pub fn step_frame_graft_for_frame(
        &mut self,
        frame_id: u32,
        graft_held: bool,
        graft_held_last_tick: bool,
        dt: f32,
    ) {
        let Some(frame_idx) = self.frames.iter().position(|f| f.id == frame_id) else {
            return;
        };
        if self.frame_combats[frame_idx].downed {
            return;
        }
        let pos = self.frames[frame_idx].position;
        self.step_field_graft(frame_idx, pos, graft_held, graft_held_last_tick, dt);
    }

    pub fn set_frame_aim_yaw(&mut self, frame_id: u32, yaw: f32) {
        let Some(idx) = self.frames.iter().position(|f| f.id == frame_id) else {
            return;
        };
        self.frames[idx].yaw = yaw;
        self.frame_combats[idx].yaw = yaw;
        let (forward, _) = yaw_basis(yaw);
        let pos = self.frames[idx].position;
        self.step_frame_ik(idx, pos + Vec3::Y * 5.0 + forward * 40.0, FIXED_DT);
    }

    pub fn frame_primary_weapon_info(
        &self,
        frame_id: u32,
    ) -> Option<(Option<FrameWeaponKind>, Vec3, bool)> {
        let idx = self.frames.iter().position(|f| f.id == frame_id)?;
        let combat = &self.frame_combats[idx];
        if combat.downed {
            return None;
        }
        let right_severed = combat.limb(LimbSocket::RightArm).severed;
        let muzzle = combat.right_arm_pose.wrist;
        Some((combat.primary_weapon, muzzle, right_severed))
    }

    pub fn bot_frames_snapshot(&self) -> Vec<(u32, Faction, FrameModelKind, Vec3)> {
        let Some(director) = &self.skirmish else {
            return Vec::new();
        };
        director
            .bot_frames
            .iter()
            .filter_map(|bf| {
                let fi = self.frames.iter().position(|f| f.id == bf.frame_id)?;
                (!self.frame_combats[fi].downed && !self.frames[fi].occupied_by_pilot
                    && (director.multiplayer_managed || !self.knox_controls_frame(bf.frame_id))).then_some((
                    bf.frame_id,
                    bf.faction,
                    bf.kind,
                    self.frames[fi].position,
                ))
            })
            .collect()
    }

    pub fn infantry_faction(&self, idx: usize) -> Option<Faction> {
        self.skirmish
            .as_ref()?
            .infantry
            .get(idx)
            .map(|i| i.snap.faction)
    }

    pub fn raycast_combat_targets_pub(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_range: f32,
        exclude_frame_id: Option<u32>,
    ) -> (f32, Option<CombatHitTarget>) {
        self.raycast_combat_targets(origin, dir, max_range, exclude_frame_id)
    }

    pub fn apply_combat_hit_pub(&mut self, hit: Option<CombatHitTarget>, damage: f32) -> bool {
        self.apply_combat_hit(hit, damage)
    }

    pub fn push_tracer(&mut self, start: Vec3, end: Vec3, hit_target: bool, weapon: WeaponKind) {
        self.tracers.push(TracerSnapshot {
            start,
            end,
            age: 0.0,
            lifetime: TRACER_LIFETIME_SEC,
            hit_target,
            weapon,
        });
    }

    pub fn push_weapon_fired(
        &mut self,
        weapon: WeaponKind,
        origin: Vec3,
        end: Vec3,
        hit_target: bool,
    ) {
        self.events.push(CombatEvent::WeaponFired {
            weapon,
            origin,
            muzzle: origin,
            end,
            contact: None,
            hit_target,
        });
    }

    pub fn push_primary_weapon_offline(&mut self, frame_id: u32) {
        self.frame_combat_events
            .push(FrameCombatEvent::PrimaryWeaponOffline { frame_id });
    }

    pub fn reset_for_rematch(&mut self, scene: &SectorScene, config: SkirmishConfig) {
        self.melee = melee::MeleeState::default();
        self.events.clear();
        self.frame_events.clear();
        self.frame_combat_events.clear();
        self.skirmish_events.clear();
        self.knox_events.clear();
        self.knox_bark_events.clear();
        self.knox_fire_cooldown = 0.0;
        self.spawn_scene_entities(scene);
        self.enable_skirmish(scene, config);
        if let Some(director) = &mut self.skirmish {
            director.multiplayer_managed = true;
        }
        self.knox = KnoxRuntime::new(Some(LanternCoreId(1)));
        let starting_weapon =
            WeaponState::from_spec(self.weapons.spec(WeaponKind::M76MinutemanRifle));
        let mut pilot = *self
            .ecs
            .get::<&PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
        pilot.feet_pos = scene.pilot_spawn;
        pilot.velocity = Vec3::ZERO;
        pilot.yaw = scene.pilot_spawn_yaw;
        pilot.pitch = 0.0;
        pilot.roll = 0.0;
        pilot.eye_offset_y = self.tuning.eye_height;
        pilot.grounded = false;
        pilot.sprinting = false;
        pilot.traversal = TraversalState::Airborne;
        pilot.slide_cooldown = 0.0;
        pilot.double_jump_available = true;
        pilot.wall_run_timer = 0.0;
        pilot.last_kicked_wall_normal = None;
        pilot.mantle = None;
        pilot.grapple_timer = 0.0;
        pilot.weapon = starting_weapon;
        pilot.recoil_pitch_offset = 0.0;
        pilot.fire_held_last_tick = false;
        pilot.graft_held_last_tick = false;
        pilot.active_frame_id = None;
        pilot.carried_core = Some(LanternCoreId(1));
        pilot.camera_mode = CameraMode::ThirdPersonChase;
        *self
            .ecs
            .get::<&mut PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists") = pilot;
    }

    pub fn set_frame_occupied(&mut self, frame_id: u32, occupied: bool) {
        if let Some(frame) = self.frames.iter_mut().find(|f| f.id == frame_id) {
            frame.occupied_by_pilot = occupied;
        }
    }

    pub fn move_autonomous_frame(&mut self, frame_id: u32, goal: Vec3, dt: f32) {
        let Some(index) = self.frames.iter().position(|f| f.id == frame_id) else {
            return;
        };
        let frame = self.frames[index];
        if frame.occupied_by_pilot || self.frame_combats[index].downed || dt <= 0.0 {
            return;
        }
        let motion = self.partner_motion(frame, goal, 4.0, dt, 6.5);
        self.advance_autonomous_frame(index, motion, dt);
    }

    pub fn issue_tactical_command(&mut self, cmd: TacticalCommand) {
        match cmd {
            TacticalCommand::OrderPartnerPosture(posture) => {
                self.set_knox_posture(posture);
            }
            TacticalCommand::SelectRespawn(choice) => {
                if let Some(director) = &mut self.skirmish {
                    director.selected_respawn = choice;
                }
            }
            TacticalCommand::OrderSquadObjective(zone) => {
                if let Some(director) = &mut self.skirmish {
                    director.order_squad(zone);
                    self.skirmish_events
                        .push(SkirmishEvent::SquadObjectiveOrdered { zone });
                }
            }
            TacticalCommand::AttemptMindHopInfantry { infantry_id } => {
                self.skirmish_events
                    .push(SkirmishEvent::MindHopRefusedEmbodiedPilot { infantry_id });
            }
        }
    }

    pub fn damage_pilot(&mut self, damage: f32) {
        let damage = damage.max(0.0);
        let Some(director) = &mut self.skirmish else {
            return;
        };
        if director.pilot_downed || damage <= 0.0 {
            return;
        }
        director.pilot_health = (director.pilot_health - damage).max(0.0);
        if director.pilot_health <= 0.0 {
            director.pilot_downed = true;
            director.pilot_respawn_timer = director.config.respawn_delay_sec;
            self.skirmish_events.push(SkirmishEvent::PilotDowned {
                respawn_delay_sec: director.config.respawn_delay_sec,
            });
        }
    }

    fn step_skirmish(&mut self, pilot_pos: Vec3, dt: f32) {
        let Some(mut director) = self.skirmish.take() else {
            return;
        };

        // Handle Pilot respawn timer when downed.
        if director.pilot_downed {
            director.pilot_respawn_timer = (director.pilot_respawn_timer - dt).max(0.0);
            if director.pilot_respawn_timer == 0.0 && director.outcome == MatchOutcome::InProgress {
                let (choice, pos) = director.resolve_respawn_position();
                director.pilot_downed = false;
                director.pilot_health = PILOT_MAX_HEALTH;
                self.set_pilot_pose(pos, 0.0, 0.0);
                self.skirmish_events
                    .push(SkirmishEvent::PilotRespawned { choice, position: pos });
            }
        }

        director.plan_assault(self, pilot_pos);
        director.advance_flank();
        director.advance_patrol();
        self.plan_formations(&mut director);
        let mut frame_positions = Vec::new();
        let free_battle = !director.multiplayer_managed && director.scripted_objective.is_none();
        if director.outcome == MatchOutcome::InProgress {
            for idx in 0..director.bot_frames.len() {
                let bf_id = director.bot_frames[idx].frame_id;
                let bf_faction = director.bot_frames[idx].faction;
                let bf_kind = director.bot_frames[idx].kind;
                let goal_opt = director.frame_post(idx);
                let Some(f_idx) = self.frames.iter().position(|f| f.id == bf_id) else {
                    continue;
                };
                if self.frame_combats[f_idx].downed || self.frames[f_idx].occupied_by_pilot
                    || (!director.multiplayer_managed
                        && (self.knox_controls_frame(bf_id)
                            || self.frames[f_idx].power == ChassisPowerState::Inert))
                {
                    self.cancel_bot_melee(bf_id);
                    director.bot_frames[idx].escort = Escort::default();
                    director.bot_frames[idx].evasion = Evasion::default();
                    director.bot_frames[idx].overwatch = None;
                    continue;
                }
                if (!free_battle || self.stagger(bf_id) > 0.)
                    && self.frames[f_idx].lift_hold > 0.
                    && !director.bot_frames[idx].evasion.maneuvering()
                {
                    let frame = &mut self.frames[f_idx];
                    frame.velocity.y = frame.velocity.y.min(0.);
                    frame.reset_drive();
                }
                if self.stagger(bf_id) > 0.0 {
                    self.cancel_bot_melee(bf_id);
                    director.bot_frames[idx].escort = Escort::default();
                    self.cancel_evasion(f_idx, &mut director.bot_frames[idx]);
                    director.bot_frames[idx].overwatch = None;
                    // Keep gravity and capture presence, but interrupt pathing and fire.
                    if free_battle {
                        self.frames[f_idx].reset_drive();
                        self.set_frame_shield_raised(bf_id, false);
                    }
                    self.advance_autonomous_frame(f_idx, Vec3::ZERO, dt);
                    frame_positions.push((bf_faction, self.frames[f_idx].position));
                    continue;
                }
                let bf = &mut director.bot_frames[idx];
                bf.path_timer = (bf.path_timer - dt).max(0.0);
                let pos = self.frames[f_idx].position;
                if let Some((goal, standoff)) = goal_opt
                    && bf.path_timer <= 0.0 && !bf.evasion.maneuvering()
                    && (goal - pos).with_y(0.0).length() > standoff
                {
                    bf.path_timer = BOT_FRAME_REPATH_SEC;
                    bf.path = self.frame_path(pos, goal);
                }
                let escort = if free_battle && !bf.evasion.maneuvering()
                    && !bf.coordination.busy() && self.bot_melee_pose(bf_id).is_none()
                {
                    self.escort_guard(&director, idx, dt)
                } else {
                    None
                };
                if !free_battle || director.recall_overwatch(idx) {
                    director.bot_frames[idx].overwatch = None;
                }
                let bf = &mut director.bot_frames[idx];
                bf.escort = escort.unwrap_or_default();
                if free_battle {
                    if bf.escort.active() || bf.coordination.withdrawing() {
                        self.set_frame_shield_raised(bf_id, true);
                    } else {
                        self.update_bot_guard(f_idx, bf.fire_cooldown);
                    }
                } else {
                    self.cancel_bot_melee(bf_id);
                    self.cancel_evasion(f_idx, bf);
                }
                if let Some((goal, standoff)) = goal_opt {
                    if free_battle {
                        self.advance_tactical_frame(f_idx, bf, goal, standoff, dt);
                    } else {
                        let speed = self.frame_variants.spec(bf_kind).walk_speed * 0.65;
                        let motion = routing::follow(&mut bf.path, pos, goal, standoff, speed, dt);
                        self.advance_autonomous_frame(f_idx, motion, dt);
                    }
                }
                let my_pos = self.frames[f_idx].position;
                frame_positions.push((bf_faction, my_pos));
                bf.fire_cooldown = (bf.fire_cooldown - dt).max(0.0);
            }
        }

        // Include the Pilot's autonomous Knox Frame if active.
        if let KnoxCoreState::AutonomousFrame { frame_id, .. } = self.knox.state()
            && let Some(f) = self.frames.iter().find(|f| f.id == frame_id)
        {
            frame_positions.push((director.config.pilot_faction, f.position));
        }

        let dispatcher = DefaultQueryDispatcher;
        let queries = self.environment_query_pipeline(&dispatcher);
        let formations = !director.multiplayer_managed;
        let on_foot = !director.pilot_downed && self.active_frame().is_none();
        let escort = self.escort_plan(&director);
        let mut traffic = infantry::Traffic::snapshot(self, &director);
        let tick = director.ai_tick_counter;
        let pilot_team = director.config.pilot_faction;
        let inf_tracers = director.step_infantry(
            dt,
            |bot, zone| {
                let start = bot.snap.position;
                if !free_battle {
                    bot.rejoin_distance = 0.;
                }
                if !escort.advance(&queries, bot, zone, dt) {
                    self.advance_infantry(&queries, bot, zone, dt, formations, &mut traffic);
                }
                bot.velocity = if dt > 0. && free_battle {
                    (bot.snap.position - start).with_y(0.) / dt
                } else {
                    Vec3::ZERO
                };
                if free_battle {
                    infantry::face_approach(bot, zone, dt, tick, |guard, a, b| {
                        let pilot = (on_foot && guard.snap.faction == pilot_team).then_some(pilot_pos);
                        traffic.clear_lane(guard, a, b) && !self.legs_block_shot(a, b)
                            && self.clear_infantry_shot(a, b, pilot)
                    });
                }
            },
            |start, end| {
                (!free_battle || !self.legs_block_shot(start, end))
                    && self.clear_infantry_shot(start, end, on_foot.then_some(pilot_pos))
            },
        );
        director.step_zones_and_tickets(pilot_pos, &frame_positions, dt, &mut self.skirmish_events);

        // Restore the director before tracing Frame shots so Infantry can block
        // them and a downed Chassis is charged to its controlling faction.
        self.skirmish = Some(director);
        if free_battle {
            self.resolve_bot_melee();
        }
        self.fire_bot_frames();
        for tracer in inf_tracers {
            let weapon = match tracer.faction {
                Faction::ContinentalMilitia => WeaponKind::M76MinutemanRifle,
                Faction::OrbitalCrown => WeaponKind::CrownCoilCarbine,
            };
            self.tracers.push(TracerSnapshot {
                start: tracer.start,
                end: tracer.end,
                age: 0.0,
                lifetime: TRACER_LIFETIME_SEC,
                hit_target: false,
                weapon,
            });
        }
    }

    pub fn drain_knox_events(&mut self) -> Vec<KnoxEvent> {
        std::mem::take(&mut self.knox_events)
    }

    pub fn drain_knox_barks(&mut self) -> Vec<KnoxBarkEvent> {
        std::mem::take(&mut self.knox_bark_events)
    }

    pub fn update_weapons(&mut self, weapons: WeaponCatalog) {
        self.weapons = weapons;
        for pickup in &mut self.dropped_weapons {
            let spec = self.weapons.spec(pickup.kind);
            pickup.display_name = spec.display_name.clone();
            pickup.ammo_in_mag = pickup.ammo_in_mag.min(spec.magazine_size);
        }
        let mut pilot = self
            .ecs
            .get::<&mut PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
        let max_mag = self.weapons.spec(pilot.weapon.kind).magazine_size;
        pilot.weapon.ammo_in_mag = pilot.weapon.ammo_in_mag.min(max_mag);
    }

    pub fn weapon_spec(&self, kind: WeaponKind) -> &WeaponSpec {
        self.weapons.spec(kind)
    }

    pub fn dummies(&self) -> Vec<DummySnapshot> {
        self.dummies.clone()
    }

    pub fn dropped_weapons(&self) -> Vec<DroppedWeaponSnapshot> {
        self.dropped_weapons.clone()
    }

    pub fn active_tracers(&self) -> &[TracerSnapshot] {
        &self.tracers
    }

    fn nearby_pickup_index(&self, feet_pos: Vec3) -> Option<usize> {
        let pilot_mid = feet_pos + Vec3::Y * 0.9;
        self.dropped_weapons
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let d = (p.position - pilot_mid).length();
                (d <= PICKUP_INTERACT_RANGE).then_some((i, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    pub fn nearby_weapon_pickup(&self) -> Option<DroppedWeaponSnapshot> {
        let feet_pos = self
            .ecs
            .get::<&PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists")
            .feet_pos;
        let idx = self.nearby_pickup_index(feet_pos)?;
        Some(self.dropped_weapons[idx].clone())
    }

    pub fn drain_events(&mut self) -> Vec<CombatEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn frame_tuning(&self) -> &FrameTuning {
        &self.frame_tuning
    }

    pub fn update_frame_tuning(&mut self, tuning: FrameTuning) {
        // Preserve per-variant max_core_armor from frame_variants.ron; only refresh warning threshold.
        for frame in &mut self.frames {
            sync_frame_hull_ratios(frame, tuning.critical_hull_ratio);
        }
        self.frame_tuning = tuning;
    }

    pub fn frames(&self) -> Vec<FrameSnapshot> {
        self.frames.clone()
    }

    pub fn frame_combat_snapshot(&self, frame_id: u32) -> Option<FrameCombatSnapshot> {
        self.frame_combats
            .iter()
            .find(|c| c.frame_id == frame_id)
            .copied()
    }

    pub fn frame_combat_snapshots(&self) -> Vec<FrameCombatSnapshot> {
        self.frame_combats.clone()
    }

    pub fn active_frame(&self) -> Option<FrameSnapshot> {
        let id = self
            .ecs
            .get::<&PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists")
            .active_frame_id?;
        self.frames.iter().find(|f| f.id == id).copied()
    }

    fn nearby_frame_index(&self, feet_pos: Vec3) -> Option<(usize, f32)> {
        self.frames
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                if self.frame_combats[i].downed {
                    return None;
                }
                let dx = f.position.x - feet_pos.x;
                let dz = f.position.z - feet_pos.z;
                let dy = (f.position.y - feet_pos.y).abs();
                let horiz = (dx * dx + dz * dz).sqrt();
                (horiz <= self.frame_tuning.embark_range && dy <= 6.2).then_some((i, horiz))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    pub fn nearby_frame(&self) -> Option<FrameSnapshot> {
        let pilot = self
            .ecs
            .get::<&PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
        if pilot.active_frame_id.is_some() {
            return None;
        }
        let (idx, _) = self.nearby_frame_index(pilot.feet_pos)?;
        Some(self.frames[idx])
    }

    pub fn drain_frame_events(&mut self) -> Vec<FrameEvent> {
        std::mem::take(&mut self.frame_events)
    }

    pub fn drain_frame_combat_events(&mut self) -> Vec<FrameCombatEvent> {
        std::mem::take(&mut self.frame_combat_events)
    }

    pub fn dropped_frame_weapons(&self) -> Vec<DroppedFrameWeaponSnapshot> {
        self.dropped_frame_weapons.clone()
    }

    pub fn severed_debris(&self) -> Vec<SeveredLimbDebrisSnapshot> {
        self.severed_debris.clone()
    }

    pub fn socket_hazards(&self) -> Vec<SocketSparkSmokeSnapshot> {
        self.socket_hazards.clone()
    }

    fn nearby_dropped_frame_weapon_index(&self, frame_pos: Vec3) -> Option<usize> {
        let max_range = self.frame_tuning.frame_pickup_range;
        self.dropped_frame_weapons
            .iter()
            .enumerate()
            .filter_map(|(i, w)| {
                within_planar_and_vertical(frame_pos, w.position, max_range, 5.5)
                    .map(|d| (i, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    pub fn nearby_dropped_frame_weapon(&self) -> Option<DroppedFrameWeaponSnapshot> {
        let frame = self.active_frame()?;
        let idx = self.nearby_dropped_frame_weapon_index(frame.position)?;
        Some(self.dropped_frame_weapons[idx])
    }

    fn select_graft_debris_index(&self, frame_idx: usize, frame_pos: Vec3) -> Option<usize> {
        let max_range = self.frame_tuning.field_graft_range;
        let mut best_damaged: Option<(usize, f32)> = None;
        let mut best_any: Option<(usize, f32)> = None;
        for (i, d) in self.severed_debris.iter().enumerate() {
            let Some(side) = d.salvageable_arm else {
                continue;
            };
            let Some(dist) = within_planar_and_vertical(frame_pos, d.position, max_range, 5.5)
            else {
                continue;
            };
            if best_any.is_none_or(|(_, bd)| dist < bd) {
                best_any = Some((i, dist));
            }
            if self.frame_combats[frame_idx]
                .limb(side.socket())
                .is_damaged_or_severed()
                && best_damaged.is_none_or(|(_, bd)| dist < bd)
            {
                best_damaged = Some((i, dist));
            }
        }
        best_damaged.or(best_any).map(|(i, _)| i)
    }

    pub fn nearby_salvageable_debris(&self) -> Option<SeveredLimbDebrisSnapshot> {
        let frame = self.active_frame()?;
        let frame_idx = self.frames.iter().position(|f| f.id == frame.id)?;
        let idx = self.select_graft_debris_index(frame_idx, frame.position)?;
        Some(self.severed_debris[idx])
    }

    pub fn set_pilot_has_core(&mut self, core: Option<LanternCoreId>) {
        let mut pilot = self
            .ecs
            .get::<&mut PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
        pilot.carried_core = core;
    }

    pub fn set_frame_power(&mut self, frame_id: u32, power: ChassisPowerState) {
        if let Some(frame) = self.frames.iter_mut().find(|f| f.id == frame_id) {
            frame.power = power;
        }
    }

    pub fn set_frame_pose(&mut self, frame_id: u32, pos: Vec3, yaw: f32) {
        let Some(frame_idx) = self.frames.iter().position(|f| f.id == frame_id) else {
            return;
        };
        let frame = &mut self.frames[frame_idx];
        frame.position = pos;
        frame.velocity = Vec3::ZERO;
        frame.yaw = yaw;
        frame.reset_drive();
        self.frame_combats[frame_idx].position = pos;
        self.frame_combats[frame_idx].yaw = yaw;
        let (forward, _) = yaw_basis(yaw);
        self.step_frame_ik(frame_idx, pos + Vec3::Y * 5.0 + forward * 40.0, FIXED_DT);
    }

    pub fn damage_frame(&mut self, frame_id: u32, damage: f32) {
        self.damage_frame_limb(frame_id, LimbSocket::Core, damage);
    }

    /// Applies hitscan/combat damage to a specific Tactical Frame socket, honoring off-hand shield
    /// mitigation, pauldron damage absorption, limb severance penalties, debris spawning, and Core downing.
    pub fn damage_frame_limb(&mut self, frame_id: u32, socket: LimbSocket, raw_damage: f32) {
        self.damage_limb_with_guard(frame_id, socket, raw_damage, true);
    }

    fn damage_limb_with_guard(
        &mut self,
        frame_id: u32,
        socket: LimbSocket,
        raw_damage: f32,
        frontal: bool,
    ) {
        if socket == LimbSocket::RightArm
            && self
                .finale
                .as_ref()
                .is_some_and(|d| d.prototype_frame_id == frame_id)
        {
            return;
        }
        let Some(frame_idx) = self.frames.iter().position(|f| f.id == frame_id) else {
            return;
        };
        let raw_damage = raw_damage.max(0.0);
        if raw_damage <= 0.0 {
            return;
        }
        let crit_ratio = self.frame_tuning.critical_hull_ratio;
        let frame_kind = self.frames[frame_idx].kind;
        let variant = self.frame_variants.spec(frame_kind);
        let absorb = variant.pauldron_damage_absorption.clamp(0.0, 0.9);
        let left_shield_origin = self.frame_combats[frame_idx].limb(LimbSocket::LeftArm).origin_kind;
        let shield_mult = self
            .frame_variants
            .spec(left_shield_origin)
            .shield_damage_multiplier
            .clamp(0.1, 1.0);
        let frame_pos = self.frames[frame_idx].position;
        let tilt_rot = self.frame_combats[frame_idx].tilt_rotation();

        if self.frame_combats[frame_idx].downed {
            return;
        }

        // Raised off-hand shield mitigates frontal damage according to the shield limb's variant.
        let mitigated_by_shield = frontal && raised_shield(&self.frame_combats[frame_idx]);
        let mut effective_damage = if mitigated_by_shield {
            raw_damage * shield_mult
        } else {
            raw_damage
        };

        // Hits to an arm divert a share to its matching Pauldron while the Pauldron remains intact.
        let mut buffered_by_pauldron = false;
        let mut pauldron_severed: Option<(LimbSocket, FrameModelKind)> = None;
        let pauldron_socket = ArmSide::from_socket(socket).map(ArmSide::pauldron);
        if let Some(p_sock) = pauldron_socket {
            let p_state = self.frame_combats[frame_idx].limb(p_sock);
            if !p_state.severed && p_state.durability > 0.0 {
                let absorbed = effective_damage * absorb;
                effective_damage -= absorbed;
                buffered_by_pauldron = true;
                let p_mut = self.frame_combats[frame_idx].limb_mut(p_sock);
                p_mut.durability = (p_mut.durability - absorbed).max(0.0);
                let p_rem = p_mut.durability;
                let p_origin = p_mut.origin_kind;
                self.frame_combat_events.push(FrameCombatEvent::LimbDamaged {
                    frame_id,
                    socket: p_sock,
                    damage: absorbed,
                    remaining: p_rem,
                    buffered_by_pauldron: false,
                    mitigated_by_shield,
                });
                if p_rem <= 0.0 {
                    p_mut.severed = true;
                    pauldron_severed = Some((p_sock, p_origin));
                }
            }
        }
        if let Some((p_sock, p_origin)) = pauldron_severed {
            if self.knox_controls_frame(frame_id) {
                self.emit_knox_bark(KnoxBarkTrigger::HeavyDamage);
            }
            self.sever_socket(SeverSocketParams {
                frame_id,
                frame_kind,
                frame_pos,
                tilt_rot,
                socket: p_sock,
                origin_kind: p_origin,
                salvageable_arm: None,
                remaining_armor: 0.0,
                max_armor: 0.0,
                mounted_weapon: None,
                mounted_shield: false,
            });
        }

        // Apply remaining damage to the targeted socket.
        let limb_before = self.frame_combats[frame_idx].limb(socket);
        if limb_before.severed {
            return;
        }
        let origin_kind = limb_before.origin_kind;
        let max_armor = limb_before.max_durability;
        let min_durability = if socket == LimbSocket::Core
            && self.finale_sacrifice_protected
            && self
                .finale
                .as_ref()
                .is_some_and(|d| d.prototype_frame_id == frame_id)
        {
            1.0
        } else {
            0.0
        };
        let limb_mut = self.frame_combats[frame_idx].limb_mut(socket);
        limb_mut.durability = (limb_mut.durability - effective_damage).max(min_durability);
        let remaining = limb_mut.durability;
        self.frame_combat_events.push(FrameCombatEvent::LimbDamaged {
            frame_id,
            socket,
            damage: effective_damage,
            remaining,
            buffered_by_pauldron,
            mitigated_by_shield,
        });

        if socket == LimbSocket::Core {
            let was_critical = self.frames[frame_idx].critical_eject_warning;
            self.frames[frame_idx].hull = remaining;
            sync_frame_hull_ratios(&mut self.frames[frame_idx], crit_ratio);
            let now_critical = self.frames[frame_idx].critical_eject_warning;
            self.frame_events.push(FrameEvent::HullDamaged {
                frame_id,
                damage: effective_damage,
                remaining_hull: remaining,
                critical: now_critical,
            });
            if now_critical && !was_critical {
                self.frame_combat_events
                    .push(FrameCombatEvent::CoreCritical { frame_id });
            }
            if remaining <= 0.0 {
                self.down_frame(frame_idx);
            } else if remaining <= self.frames[frame_idx].max_hull * 0.5
                && self.knox_controls_frame(frame_id)
                && self.knox.latch_heavy_damage_bark()
            {
                self.emit_knox_bark(KnoxBarkTrigger::HeavyDamage);
            }
            return;
        }

        if remaining > 0.0 {
            return;
        }

        // Socket hit 0 durability: sever and apply real combat penalties.
        // Ruined 0-HP arms severed from living Frames are NOT salvageable for Field Grafting.
        self.frame_combats[frame_idx].limb_mut(socket).severed = true;
        self.melee.arm_lost(frame_id, frame_kind, socket);
        match socket {
            LimbSocket::Head => {
                self.frame_combats[frame_idx].optics_comms_degraded = true;
                self.frame_combat_events
                    .push(FrameCombatEvent::OpticsCommsDegraded { frame_id });
            }
            LimbSocket::LeftArm => {
                let had_shield = self.frame_combats[frame_idx].has_offhand_shield;
                self.frame_combats[frame_idx].has_offhand_shield = false;
                self.frame_combats[frame_idx].shield_raised = false;
                if had_shield {
                    self.frame_combat_events
                        .push(FrameCombatEvent::OffhandShieldLost { frame_id });
                }
            }
            LimbSocket::RightArm => {
                let dropped_wpn = self.frame_combats[frame_idx].primary_weapon.take();
                if let Some(weapon) = dropped_wpn {
                    let drop_pos = frame_pos
                        + tilt_rot * socket_local_offset(frame_kind, LimbSocket::RightArm)
                        + Vec3::new(1.1, -3.8, -0.4);
                    self.spawn_dropped_frame_weapon(
                        weapon,
                        drop_pos.max(Vec3::new(f32::NEG_INFINITY, 0.30, f32::NEG_INFINITY)),
                    );
                    self.frame_combat_events
                        .push(FrameCombatEvent::PrimaryWeaponDropped { frame_id, weapon });
                }
            }
            LimbSocket::LeftPauldron | LimbSocket::RightPauldron | LimbSocket::Core => {}
        }
        if socket != LimbSocket::Core {
            if self.knox_controls_frame(frame_id) {
                self.emit_knox_bark(KnoxBarkTrigger::HeavyDamage);
            }
            self.sever_socket(SeverSocketParams {
                frame_id,
                frame_kind,
                frame_pos,
                tilt_rot,
                socket,
                origin_kind,
                salvageable_arm: None,
                remaining_armor: 0.0,
                max_armor,
                mounted_weapon: None,
                mounted_shield: false,
            });
        }
    }

    fn down_frame(&mut self, frame_idx: usize) {
        let frame_id = self.frames[frame_idx].id;
        if self.finale_sacrifice_protected
            && self
                .finale
                .as_ref()
                .is_some_and(|d| d.prototype_frame_id == frame_id)
        {
            return;
        }
        let frame_kind = self.frames[frame_idx].kind;
        let frame_pos = self.frames[frame_idx].position;
        let frame_yaw = self.frames[frame_idx].yaw;
        let tilt_rot = self.frame_combats[frame_idx].tilt_rotation();

        let was_occupied = self.frames[frame_idx].occupied_by_pilot;
        let docked_core = match self.frames[frame_idx].power {
            ChassisPowerState::Powered { core } => Some(core),
            ChassisPowerState::Inert => None,
        };
        self.frame_combats[frame_idx].downed = true;
        self.frames[frame_idx].reset_drive();
        self.frame_combats[frame_idx].shield_raised = false;
        self.frames[frame_idx].occupied_by_pilot = false;
        self.frame_combat_events
            .push(FrameCombatEvent::FrameDowned { frame_id });

        // Deduct tickets when a controlled/powered Frame (player-owned, AI bot, or Knox-controlled) is downed.
        let knox_controls = self.knox_controls_frame(frame_id);
        if let Some(faction) = self.frame_owner_faction(frame_id)
            && let Some(director) = &mut self.skirmish
        {
            director.deduct_tickets(faction, FRAME_TICKET_COST);
        }

        // Auto-eject Pilot if still seated inside the downed Chassis.
        let mut pilot = *self
            .ecs
            .get::<&PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
        let is_irreplaceable_loss =
            self.story_irreplaceable_frame_id == Some(frame_id) && !self.finale_sacrifice_protected;
        if is_irreplaceable_loss {
            self.frames[frame_idx].power = ChassisPowerState::Inert;
            self.story_events.push(crate::story::StoryEvent::MissionFailed {
                frame_id,
                reason: "PROTOTYPE FRAME DESTROYED — MISSION FAILED".to_string(),
            });
        }
        if pilot.active_frame_id == Some(frame_id) {
            self.melee.cancel();
            let (forward, _) = yaw_basis(frame_yaw);
            pilot.active_frame_id = None;
            pilot.feet_pos = frame_pos + Vec3::Y * 5.8 - forward * 0.8;
            let launch_velocity = Vec3::Y * self.frame_tuning.eject_up_velocity
                - forward * self.frame_tuning.eject_back_velocity;
            pilot.velocity = launch_velocity;
            pilot.grounded = false;
            pilot.double_jump_available = true;
            pilot.traversal = TraversalState::Airborne;
            *self
                .ecs
                .get::<&mut PilotComponent>(self.pilot_entity)
                .expect("pilot entity exists") = pilot;
            self.frame_events.push(FrameEvent::PilotEjected {
                frame_id,
                launch_velocity,
            });
        }
        if !is_irreplaceable_loss
            && !self.finale_sacrifice_protected
            && (!was_occupied || knox_controls)
            && let Some(core) = docked_core
        {
            self.frames[frame_idx].power = ChassisPowerState::Inert;
            // Both seated and autonomous losses return Knox. An unrelated
            // powered Chassis must never deposit its Core in this harness.
            if knox_controls {
                pilot.carried_core = Some(core);
                *self
                    .ecs
                    .get::<&mut PilotComponent>(self.pilot_entity)
                    .expect("pilot entity exists") = pilot;
                self.knox.transition_to_carried(core);
                self.knox_events.push(KnoxEvent::CoreAutoRecalled {
                    core,
                    destroyed_frame_id: frame_id,
                });
                self.emit_knox_bark(KnoxBarkTrigger::ChassisDestroyedRecall);
            }
        }

        // Shed any surviving arms as salvageable debris carrying their remaining armor and mounted gear.
        let primary_wpn = self.frame_combats[frame_idx].primary_weapon.take();
        let has_shield = self.frame_combats[frame_idx].has_offhand_shield;
        self.frame_combats[frame_idx].has_offhand_shield = false;

        for (side, wpn, shield) in [
            (ArmSide::Left, None, has_shield),
            (ArmSide::Right, primary_wpn, false),
        ] {
            let sock = side.socket();
            let arm_state = self.frame_combats[frame_idx].limb(sock);
            if arm_state.severed || arm_state.durability <= 0.0 {
                continue;
            }
            self.frame_combats[frame_idx].limb_mut(sock).severed = true;
            self.sever_socket(SeverSocketParams {
                frame_id,
                frame_kind,
                frame_pos,
                tilt_rot,
                socket: sock,
                origin_kind: arm_state.origin_kind,
                salvageable_arm: Some(side),
                remaining_armor: arm_state.durability,
                max_armor: arm_state.max_durability,
                mounted_weapon: wpn,
                mounted_shield: shield,
            });
        }
    }

    fn sever_socket(&mut self, p: SeverSocketParams) {
        let SeverSocketParams {
            frame_id,
            frame_kind,
            frame_pos,
            tilt_rot,
            socket,
            origin_kind,
            salvageable_arm,
            remaining_armor,
            max_armor,
            mounted_weapon,
            mounted_shield,
        } = p;
        self.frame_combat_events.push(FrameCombatEvent::LimbSevered {
            frame_id,
            socket,
            origin_kind,
        });
        let local_off = socket_local_offset(frame_kind, socket);
        let world_pos = frame_pos + tilt_rot * local_off;

        // Avoid duplicate hazard emitters on the same socket.
        if !self
            .socket_hazards
            .iter()
            .any(|h| h.frame_id == frame_id && h.socket == socket)
        {
            self.socket_hazards.push(SocketSparkSmokeSnapshot {
                frame_id,
                socket,
                local_offset: local_off,
                world_pos,
                age: 0.0,
            });
        }

        let (part, half_ext, side_sign) = match socket {
            LimbSocket::Head => (FramePartKind::Head, Vec3::new(0.42, 0.48, 0.42), 0.2),
            LimbSocket::LeftPauldron => (FramePartKind::LeftPauldron, Vec3::new(0.45, 0.35, 0.50), -1.0),
            LimbSocket::RightPauldron => (FramePartKind::RightPauldron, Vec3::new(0.45, 0.35, 0.50), 1.0),
            LimbSocket::LeftArm => (FramePartKind::LeftUpperArm, Vec3::new(0.85, 0.38, 0.38), -1.0),
            LimbSocket::RightArm => (FramePartKind::RightUpperArm, Vec3::new(0.85, 0.38, 0.38), 1.0),
            LimbSocket::Core => return,
        };

        let out_dir = tilt_rot * Vec3::new(side_sign, 0.85, -0.35).normalize();
        let lin_vel = out_dir * 4.2 + Vec3::Y * 1.4;
        let ang_vel = Vec3::new(4.8 * side_sign, 3.6, -5.2 * side_sign);
        let spawn_pos = world_pos + tilt_rot * Vec3::new(side_sign * 0.45, 0.15, 0.0);

        let rb = RigidBodyBuilder::dynamic()
            .pose(Pose::from_parts(
                Vector::new(spawn_pos.x, spawn_pos.y, spawn_pos.z),
                Rotation::from_xyzw(tilt_rot.x, tilt_rot.y, tilt_rot.z, tilt_rot.w),
            ))
            .linvel(Vector::new(lin_vel.x, lin_vel.y, lin_vel.z))
            .angvel(Vector::new(ang_vel.x, ang_vel.y, ang_vel.z))
            .linear_damping(0.45)
            .angular_damping(0.35)
            .build();
        let rb_handle = self.physics.bodies.insert(rb);
        let collider = ColliderBuilder::cuboid(half_ext.x, half_ext.y, half_ext.z)
            .restitution(0.28)
            .friction(0.75)
            .collision_groups(InteractionGroups::new(
                GROUP_DEBRIS,
                GROUP_ENVIRONMENT,
                InteractionTestMode::And,
            ))
            .build();
        self.physics
            .colliders
            .insert_with_parent(collider, rb_handle, &mut self.physics.bodies);

        let id = self.next_debris_id;
        self.next_debris_id += 1;
        self.debris_bodies.insert(id, rb_handle);
        self.severed_debris.push(SeveredLimbDebrisSnapshot {
            id,
            source_frame_id: frame_id,
            origin_kind,
            part,
            socket,
            position: spawn_pos,
            rotation: tilt_rot,
            linear_velocity: lin_vel,
            angular_velocity: ang_vel,
            salvageable_arm,
            remaining_armor,
            max_armor: max_armor.max(1.0),
            mounted_weapon,
            mounted_shield,
        });
    }

    fn spawn_dropped_frame_weapon(&mut self, kind: FrameWeaponKind, position: Vec3) {
        let id = self.next_frame_weapon_id;
        self.next_frame_weapon_id += 1;
        self.dropped_frame_weapons.push(DroppedFrameWeaponSnapshot {
            id,
            kind,
            position,
        });
    }

    /// Computes either the collision-clamped 3P chase camera or 1P cockpit camera for a Frame.
    /// Third-person collision sweeps against environment collision groups only, ignoring Infantry/dummies.
    pub fn compute_frame_camera(
        &self,
        frame_id: u32,
        yaw: f32,
        pitch: f32,
        mode: CameraMode,
    ) -> Option<FrameCameraSnapshot> {
        let frame = self.frames.iter().find(|f| f.id == frame_id)?;
        let mut cam =
            self.compute_frame_camera_inner(frame.position, yaw, pitch, mode, Some(frame_id))?;
        if let Some(combat) = self.frame_combats.iter().find(|c| c.frame_id == frame_id)
            && !combat.limb(LimbSocket::RightArm).severed
        {
            cam.weapon_muzzle = combat.right_arm_pose.wrist;
            cam.weapon_aim_dir = (cam.aim_point - cam.weapon_muzzle).normalize_or(cam.look_dir);
        }
        Some(cam)
    }

    /// Computes the Frame camera using an explicit (e.g., render-interpolated) Frame base position.
    pub fn compute_frame_camera_at(
        &self,
        frame_pos: Vec3,
        yaw: f32,
        pitch: f32,
        mode: CameraMode,
    ) -> Option<FrameCameraSnapshot> {
        let exclude = self
            .ecs
            .get::<&PilotComponent>(self.pilot_entity)
            .ok()
            .and_then(|p| p.active_frame_id);
        self.compute_frame_camera_inner(frame_pos, yaw, pitch, mode, exclude)
    }

    fn compute_frame_camera_inner(
        &self,
        frame_pos: Vec3,
        yaw: f32,
        pitch: f32,
        mode: CameraMode,
        exclude_frame_id: Option<u32>,
    ) -> Option<FrameCameraSnapshot> {
        let ft = &self.frame_tuning;
        let (forward, right) = yaw_basis(yaw);
        let look_dir = look_direction(yaw, pitch);
        let weapon_muzzle = frame_pos + Vec3::Y * 4.2 + right * 2.1 + forward * 1.4;

        let (position, clamped) = match mode {
            CameraMode::FirstPersonCockpit => (
                frame_pos + Vec3::Y * ft.cockpit_eye_height + forward * 0.55,
                false,
            ),
            CameraMode::ThirdPersonChase => {
                let dispatcher = DefaultQueryDispatcher;
                let queries = self.environment_query_pipeline(&dispatcher);
                let probe = Ball::new(0.25);

                // First sweep horizontally from centerline out to the right-shoulder anchor so walls
                // beside the Frame never push the chase boom start inside or behind geometry.
                let center_anchor = frame_pos + Vec3::Y * ft.chase_offset_up;
                let shoulder_opts =
                    rapier3d::parry::query::details::ShapeCastOptions::with_max_time_of_impact(
                        ft.chase_offset_right,
                    );
                let center_start = Pose::from_translation(Vector::new(
                    center_anchor.x,
                    center_anchor.y,
                    center_anchor.z,
                ));
                let (anchor, shoulder_clamped) = if let Some((_handle, hit)) = queries.cast_shape(
                    &center_start,
                    Vector::new(right.x, right.y, right.z),
                    &probe,
                    shoulder_opts,
                ) {
                    let dist = (hit.time_of_impact - 0.15).max(0.0);
                    (center_anchor + right * dist, true)
                } else {
                    (center_anchor + right * ft.chase_offset_right, false)
                };

                let back = -look_dir;
                let start = Pose::from_translation(Vector::new(anchor.x, anchor.y, anchor.z));
                let opts =
                    rapier3d::parry::query::details::ShapeCastOptions::with_max_time_of_impact(
                        ft.chase_distance,
                    );
                if let Some((_handle, hit)) =
                    queries.cast_shape(&start, Vector::new(back.x, back.y, back.z), &probe, opts)
                {
                    let dist = (hit.time_of_impact - 0.15).max(0.5);
                    (anchor + back * dist, true)
                } else {
                    (anchor + back * ft.chase_distance, shoulder_clamped)
                }
            }
        };

        let (hit_dist, _) =
            self.raycast_combat_targets(position, look_dir, 200.0, exclude_frame_id);
        let aim_point = position + look_dir * hit_dist.max(4.0);
        let weapon_aim_dir = (aim_point - weapon_muzzle).normalize_or(look_dir);

        Some(FrameCameraSnapshot {
            mode,
            position,
            look_dir,
            aim_point,
            weapon_muzzle,
            weapon_aim_dir,
            clamped,
        })
    }

    fn spawn_scene_entities(&mut self, scene: &SectorScene) {
        self.autonomous_routes.clear();
        self.dummies = scene
            .target_dummies
            .iter()
            .enumerate()
            .map(|(i, d)| DummySnapshot {
                id: i as u32 + 1,
                name: d.name.clone(),
                position: d.position,
                half_extents: DUMMY_HALF_EXTENTS,
                health: d.max_health,
                max_health: d.max_health,
                destroyed: false,
                hit_flash: 0.0,
                destroyed_age: 0.0,
            })
            .collect();
        self.dropped_weapons = scene
            .weapon_pickups
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let spec = self.weapons.spec(p.kind);
                DroppedWeaponSnapshot {
                    id: i as u32 + 1,
                    kind: p.kind,
                    display_name: spec.display_name.clone(),
                    position: p.position,
                    ammo_in_mag: spec.magazine_size,
                    reserve_ammo: spec.starting_reserve,
                }
            })
            .collect();
        let mut spawned_frames = Vec::with_capacity(scene.frame_spawns.len());
        let mut spawned_combats = Vec::with_capacity(scene.frame_spawns.len());
        for (i, f) in scene.frame_spawns.iter().enumerate() {
            let (snap, combat) = self.build_frame_pair(i as u32 + 1, f.kind, f.position, f.yaw);
            spawned_frames.push(snap);
            spawned_combats.push(combat);
        }
        self.frames = spawned_frames;
        self.frame_combats = spawned_combats;
        let debris_handles: Vec<RigidBodyHandle> =
            self.debris_bodies.drain().map(|(_, h)| h).collect();
        for handle in debris_handles {
            self.remove_rigid_body(handle);
        }
        self.severed_debris.clear();
        self.socket_hazards.clear();
        self.dropped_frame_weapons = scene
            .frame_weapon_pickups
            .iter()
            .enumerate()
            .map(|(i, p)| DroppedFrameWeaponSnapshot {
                id: i as u32 + 1,
                kind: p.kind,
                position: p.position,
            })
            .collect();
        self.next_frame_weapon_id = self.dropped_frame_weapons.len() as u32 + 1;
        self.next_debris_id = 1;
        self.tracers.clear();
    }

    pub fn tuning(&self) -> &PilotTuning {
        &self.tuning
    }

    pub fn weapons(&self) -> &WeaponCatalog {
        &self.weapons
    }

    /// Applies updated Pilot tuning values in-place without resetting world state or pose.
    pub fn update_tuning(&mut self, tuning: PilotTuning) {
        self.physics.gravity = Vector::new(0.0, -tuning.gravity, 0.0);
        self.tuning = tuning;
    }

    /// Replaces courtyard collision geometry while preserving the Pilot's current pose and view.
    /// Updates the active spawn point when the scene defines one, and rescues the Pilot if below the floor.
    pub fn reload_scene(&mut self, scene: &SectorScene) {
        self.melee = melee::MeleeState::default();
        if scene.has_pilot_spawn {
            self.spawn_pos = scene.pilot_spawn;
            self.spawn_yaw = scene.pilot_spawn_yaw;
        }
        self.grapple_anchors = scene.grapple_anchors.clone();
        self.rebuild_scene_colliders(scene);
        // Ensure Pilot never stays stranded inside a reloaded Frame or loses any docked Lantern Core.
        {
            let mut pilot = self
                .ecs
                .get::<&mut PilotComponent>(self.pilot_entity)
                .expect("pilot entity exists");
            pilot.active_frame_id = None;
            if pilot.carried_core.is_none()
                && let Some(ChassisPowerState::Powered { core }) = self.frames.iter().find_map(|f| {
                    matches!(f.power, ChassisPowerState::Powered { .. }).then_some(f.power)
                })
            {
                pilot.carried_core = Some(core);
            }
            let carried = pilot.carried_core;
            self.knox.reset_for_scene(carried);
        }
        self.spawn_scene_entities(scene);
        let fell_out = self
            .ecs
            .get::<&PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists")
            .feet_pos
            .y
            < -5.0;
        if fell_out {
            self.respawn_pilot();
        }
    }

    pub fn spawn_point(&self) -> Vec3 {
        self.spawn_pos
    }

    pub fn respawn_pilot(&mut self) {
        for frame in &mut self.frames {
            frame.occupied_by_pilot = false;
        }
        self.set_pilot_pose(self.spawn_pos, self.spawn_yaw, 0.0);
    }

    /// Places the Pilot at an explicit feet position and orientation, clearing velocity and active traversal.
    /// Updates Pilot position and view angles without clearing embark or traversal state.
    pub fn sync_pilot_pose_keep_state(&mut self, feet_pos: Vec3, yaw: f32, pitch: f32) {
        if let Ok(mut pilot) = self.ecs.get::<&mut PilotComponent>(self.pilot_entity) {
            pilot.feet_pos = feet_pos;
            pilot.yaw = yaw;
            pilot.pitch = pitch.clamp(-1.54, 1.54);
        }
    }

    pub fn set_pilot_pose(&mut self, feet_pos: Vec3, yaw: f32, pitch: f32) {
        self.melee.cancel();
        let mut pilot = self
            .ecs
            .get::<&mut PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
        if let Some(active_id) = pilot.active_frame_id.take()
            && let Some(frame) = self.frames.iter_mut().find(|f| f.id == active_id)
        {
            frame.occupied_by_pilot = false;
        }
        pilot.feet_pos = feet_pos;
        pilot.velocity = Vec3::ZERO;
        pilot.yaw = yaw;
        pilot.pitch = pitch.clamp(-MAX_PITCH_RAD, MAX_PITCH_RAD);
        pilot.roll = 0.0;
        pilot.eye_offset_y = self.tuning.eye_height;
        pilot.grounded = false;
        pilot.sprinting = false;
        pilot.traversal = TraversalState::Airborne;
        pilot.slide_cooldown = 0.0;
        pilot.double_jump_available = true;
        pilot.wall_run_timer = 0.0;
        pilot.last_kicked_wall_normal = None;
        pilot.mantle = None;
        pilot.grapple_timer = 0.0;
        pilot.recoil_pitch_offset = 0.0;
        pilot.weapon.recoil_kick = 0.0;
        pilot.fire_held_last_tick = false;
    }

    fn query_pipeline<'a>(&'a self, dispatcher: &'a DefaultQueryDispatcher) -> QueryPipeline<'a> {
        self.physics.broad_phase.as_query_pipeline(
            dispatcher,
            &self.physics.bodies,
            &self.physics.colliders,
            QueryFilter::only_fixed(),
        )
    }

    fn environment_query_pipeline<'a>(
        &'a self,
        dispatcher: &'a DefaultQueryDispatcher,
    ) -> QueryPipeline<'a> {
        self.physics.broad_phase.as_query_pipeline(
            dispatcher,
            &self.physics.bodies,
            &self.physics.colliders,
            QueryFilter::only_fixed().groups(InteractionGroups::new(
                Group::ALL,
                GROUP_ENVIRONMENT,
                InteractionTestMode::And,
            )),
        )
    }

    /// Nearest solid terrain below a contact probe. Combatants, pickups
    /// and loose debris cannot support a standing boot.
    pub fn ground_below(&self, start: Vec3, depth: f32) -> Option<f32> {
        let ray = Ray::new(
            Vector::new(start.x, start.y, start.z),
            Vector::new(0., -1., 0.),
        );
        self.environment_query_pipeline(&DefaultQueryDispatcher)
            .cast_ray(&ray, depth, true)
            .filter(|(_, distance)| *distance > 0.001)
            .map(|(_, distance)| start.y - distance)
    }

    /// The local Pilot's active ledge climb, including its fixed landing point.
    pub fn pilot_mantle(&self) -> Option<MantleMotion> {
        self.ecs.get::<&PilotComponent>(self.pilot_entity).ok()?.mantle
    }

    pub fn best_grapple_candidate(&self) -> Option<GrappleAnchor> {
        let pilot = self
            .ecs
            .get::<&PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
        let eye = pilot.feet_pos + Vec3::Y * pilot.eye_offset_y;
        let look = look_direction(pilot.yaw, pilot.pitch);
        let dispatcher = DefaultQueryDispatcher;
        let queries = self.query_pipeline(&dispatcher);
        find_best_grapple_anchor(&queries, &self.grapple_anchors, eye, look, &self.tuning)
    }

    pub fn step(&mut self, input: PilotInput, dt: f32) {
        let dt = dt.max(1e-5);
        let tuning = self.tuning.clone();
        let mut pilot = *self
            .ecs
            .get::<&PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
        let was_grounded = pilot.grounded;
        self.melee.tick(dt);
        if pilot.active_frame_id.is_none() || input.eject {
            self.melee.cancel();
        }
        pilot.slide_cooldown = (pilot.slide_cooldown - dt).max(0.0);

        // First-person look: positive mouse X turns right (decreases CCW yaw around +Y).
        pilot.yaw -= input.look_delta_x * tuning.mouse_sensitivity;
        pilot.pitch = (pilot.pitch - input.look_delta_y * tuning.mouse_sensitivity)
            .clamp(-MAX_PITCH_RAD, MAX_PITCH_RAD);

        // Compute horizontal wish direction relative to yaw (yaw = 0 faces -Z).
        let (forward, right) = yaw_basis(pilot.yaw);
        let mut wish = forward * input.move_forward + right * input.move_right;
        let has_move = wish.length_squared() > 1e-6;
        if has_move {
            wish = wish.normalize();
        }
        let sprinting = input.sprint && input.move_forward > 0.1;

        self.knox.tick_timers(dt);
        self.knox_fire_cooldown = (self.knox_fire_cooldown - dt).max(0.0);

        let requested_posture = input
            .knox_posture
            .or_else(|| input.cycle_knox_posture.then(|| self.knox.posture().cycle_next()));
        if let Some(next_posture) = requested_posture {
            self.set_knox_posture(next_posture);
        }

        if input.toggle_camera && pilot.active_frame_id.is_some() {
            pilot.camera_mode = match pilot.camera_mode {
                CameraMode::ThirdPersonChase => CameraMode::FirstPersonCockpit,
                CameraMode::FirstPersonCockpit => CameraMode::ThirdPersonChase,
            };
            self.frame_events.push(FrameEvent::CameraToggled {
                mode: pilot.camera_mode,
            });
        }

        if let Some(frame_id) = pilot.active_frame_id {
            self.step_active_frame(&mut pilot, frame_id, input, wish, forward, dt);
            if !self.cover.broken.is_empty() {
                self.step_unoccupied_frames(dt);
            }
            let active_pos = self
                .frames
                .iter()
                .find(|f| f.id == frame_id)
                .map(|f| f.position)
                .unwrap_or(pilot.feet_pos);
            // Publish the seat change before incoming fire can eject the Pilot.
            *self
                .ecs
                .get::<&mut PilotComponent>(self.pilot_entity)
                .expect("pilot entity exists") = pilot;
            self.step_skirmish(active_pos, dt);
            self.step_finale(dt);
            self.tick += 1;
            return;
        }

        // Let unoccupied airborne Frames settle cleanly onto the courtyard floor, vent overdrive, and step Knox AI.
        for frame in &mut self.frames {
            if !frame.occupied_by_pilot
                && frame.kind == FrameModelKind::Prototype
                && let Some(crate::frame::OverdriveTransition::Cooled) = frame.overdrive.tick(false, dt)
            {
                self.frame_events.push(FrameEvent::OverdriveCooled {
                    frame_id: frame.id,
                });
            }
        }
        self.step_unoccupied_frames(dt);
        self.step_knox_autonomous(pilot.feet_pos, pilot.grounded, dt);
        self.step_skirmish(pilot.feet_pos, dt);
        // A squad volley can destroy Knox's Chassis while the Pilot is on foot.
        // Carry that recall into this tick's movement and interaction update.
        if let KnoxCoreState::CarriedByPilot { core } = self.knox.state()
            && self.ecs.get::<&PilotComponent>(self.pilot_entity).expect("pilot entity exists").carried_core == Some(core)
        {
            pilot.carried_core = Some(core);
        }
        self.step_finale(dt);

        // Handle Lantern Core extraction or Frame embark before weapon pickup if closer/no pickup.
        if input.extract_core
            && pilot.carried_core.is_none()
            && let Some((frame_idx, _)) = self.nearby_frame_index(pilot.feet_pos)
            && let ChassisPowerState::Powered { core } = self.frames[frame_idx].power
        {
            let frame_id = self.frames[frame_idx].id;
            self.frames[frame_idx].power = ChassisPowerState::Inert;
            pilot.carried_core = Some(core);
            self.knox.transition_to_carried(core);
            self.frame_events
                .push(FrameEvent::CoreExtracted { frame_id, core });
        }

        let mut frame_embarked_this_tick = false;
        let mut consume_interact_for_frame = false;
        if input.interact {
            let pickup_dist = self.nearby_pickup_index(pilot.feet_pos).map(|idx| {
                let pilot_mid = pilot.feet_pos + Vec3::Y * 0.9;
                (self.dropped_weapons[idx].position - pilot_mid).length()
            });
            let frame_hit = self.nearby_frame_index(pilot.feet_pos);
            if let Some((frame_idx, frame_dist)) = frame_hit
                && pickup_dist.is_none_or(|pd| frame_dist < pd)
            {
                consume_interact_for_frame = true;
                frame_embarked_this_tick = self.try_boot_or_embark_frame(&mut pilot, frame_idx);
            }
        }
        if frame_embarked_this_tick {
            self.step_fx_timers(dt);
            *self
                .ecs
                .get::<&mut PilotComponent>(self.pilot_entity)
                .expect("pilot entity exists") = pilot;
            self.tick += 1;
            return;
        }

        let weapon_input = if consume_interact_for_frame {
            PilotInput {
                interact: false,
                ..input
            }
        } else {
            input
        };
        self.step_weapon(&mut pilot, weapon_input, dt);

        let dispatcher = DefaultQueryDispatcher;
        let queries = self.query_pipeline(&dispatcher);

        // Active ledge mantle bypasses KCC edge snagging and eases smoothly onto the ledge surface.
        if let Some(mut active_mantle) = pilot.mantle {
            active_mantle.elapsed += dt;
            pilot.feet_pos = active_mantle.sample();
            pilot.velocity = Vec3::ZERO;
            pilot.sprinting = false;
            pilot.wall_run_timer = 0.0;
            pilot.last_kicked_wall_normal = None;
            pilot.grapple_timer = 0.0;
            if active_mantle.is_done() {
                pilot.double_jump_available = true;
                pilot.grounded = true;
                pilot.traversal = TraversalState::Grounded;
                pilot.mantle = None;
            } else {
                pilot.grounded = false;
                pilot.traversal = TraversalState::Mantling;
                pilot.mantle = Some(active_mantle);
            }
            pilot.eye_offset_y += (tuning.eye_height - pilot.eye_offset_y) * (1.0 - (-16.0 * dt).exp());
            pilot.roll += (0.0 - pilot.roll) * (1.0 - (-12.0 * dt).exp());
            *self
                .ecs
                .get::<&mut PilotComponent>(self.pilot_entity)
                .expect("pilot entity exists") = pilot;
            self.tick += 1;
            return;
        }

        // Try firing or releasing grapple tether.
        let mut grappling_this_tick = false;
        let mut jumped_this_tick = false;
        const GRAPPLE_AIM_LIFT: Vec3 = Vec3::new(0.0, 0.25, 0.0);
        if let TraversalState::Grappling { target, kind } = pilot.traversal {
            pilot.grapple_timer += dt;
            let to_target = target + GRAPPLE_AIM_LIFT - pilot.feet_pos;
            let dist = to_target.length();
            if input.grapple || input.jump {
                pilot.traversal = TraversalState::Airborne;
                pilot.grapple_timer = 0.0;
                if input.jump {
                    pilot.velocity.y = pilot.velocity.y.max(tuning.jump_velocity * 0.8);
                    jumped_this_tick = true;
                }
            } else if dist <= tuning.grapple_arrival_distance
                || pilot.grapple_timer >= GRAPPLE_MAX_DURATION_SEC
            {
                pilot.traversal = TraversalState::Airborne;
                pilot.grapple_timer = 0.0;
                // Cap upward velocity at detach so steep upward grapples crest smoothly onto perches.
                pilot.velocity.y = pilot.velocity.y.clamp(2.8, 5.2);
                pilot.velocity.x *= 0.45;
                pilot.velocity.z *= 0.45;
            } else {
                let dir = to_target / dist.max(1e-4);
                pilot.velocity = dir * tuning.grapple_pull_speed;
                pilot.traversal = TraversalState::Grappling { target, kind };
                grappling_this_tick = true;
            }
        } else if input.grapple {
            let eye = pilot.feet_pos + Vec3::Y * pilot.eye_offset_y;
            let look = look_direction(pilot.yaw, pilot.pitch);
            if let Some(anchor) =
                find_best_grapple_anchor(&queries, &self.grapple_anchors, eye, look, &tuning)
            {
                pilot.traversal = TraversalState::Grappling {
                    target: anchor.position,
                    kind: anchor.kind,
                };
                pilot.grapple_timer = 0.0;
                pilot.double_jump_available = true;
                pilot.mantle = None;
                let dir = (anchor.position + GRAPPLE_AIM_LIFT - pilot.feet_pos).normalize_or(look);
                pilot.velocity = dir * tuning.grapple_pull_speed;
                grappling_this_tick = true;
            }
        }

        let horiz_vel = Vec3::new(pilot.velocity.x, 0.0, pilot.velocity.z);
        let horiz_speed = horiz_vel.length();

        // Enter slide when grounded, holding crouch at sprint-ish speed, and off cooldown.
        if !grappling_this_tick
            && pilot.traversal != TraversalState::Sliding
            && was_grounded
            && input.crouch
            && pilot.slide_cooldown <= 0.0
            && horiz_speed >= tuning.walk_speed * 0.9
        {
            let slide_dir = if horiz_speed > 1e-4 {
                horiz_vel / horiz_speed
            } else {
                forward
            };
            let boost = horiz_speed.max(tuning.slide_initial_speed);
            pilot.velocity.x = slide_dir.x * boost;
            pilot.velocity.z = slide_dir.z * boost;
            pilot.traversal = TraversalState::Sliding;
            pilot.slide_cooldown = SLIDE_COOLDOWN_SEC;
        }

        let mut wall_running_this_tick = false;
        if grappling_this_tick {
            // Grapple velocity is already assigned above; bypass ground/air/wall-run logic.
        } else if let TraversalState::WallRunning { wall_normal } = pilot.traversal {
            pilot.wall_run_timer += dt;
            let still_near = probe_wall_run(
                &queries,
                pilot.feet_pos,
                pilot.yaw,
                &tuning,
                pilot.last_kicked_wall_normal,
            );
            if input.jump {
                pilot.velocity = wall_kick_velocity(wall_normal, forward, &tuning);
                pilot.last_kicked_wall_normal = Some(wall_normal);
                pilot.traversal = TraversalState::Airborne;
                pilot.wall_run_timer = 0.0;
                pilot.double_jump_available = true;
                jumped_this_tick = true;
            } else if let Some(n) = still_near
                && n.dot(wall_normal) > 0.5
                && !was_grounded
                && pilot.wall_run_timer < tuning.wall_run_max_duration
                && input.move_forward > 0.05
            {
                let tangent = wall_run_tangent(n, forward);
                let horiz = tangent * tuning.wall_run_speed;
                pilot.velocity.x = horiz.x;
                pilot.velocity.z = horiz.z;
                pilot.velocity.y = (pilot.velocity.y - tuning.wall_run_gravity * dt).max(-1.2);
                pilot.traversal = TraversalState::WallRunning { wall_normal: n };
                wall_running_this_tick = true;
            } else {
                pilot.traversal = TraversalState::Airborne;
                pilot.wall_run_timer = 0.0;
            }
        } else if pilot.traversal == TraversalState::Sliding {
            if input.jump && has_headroom_to_stand(&queries, pilot.feet_pos, &tuning) {
                pilot.velocity.y = tuning.jump_velocity;
                pilot.traversal = TraversalState::Airborne;
                jumped_this_tick = true;
            } else {
                let ground_normal =
                    sample_ground_normal(&queries, pilot.feet_pos, tuning.capsule_radius);
                let keep_sliding = step_slide_velocity(
                    &mut pilot.velocity,
                    ground_normal,
                    wish,
                    input.crouch,
                    &tuning,
                    dt,
                );
                if !keep_sliding && has_headroom_to_stand(&queries, pilot.feet_pos, &tuning) {
                    pilot.traversal = if was_grounded {
                        TraversalState::Grounded
                    } else {
                        TraversalState::Airborne
                    };
                }
            }
        } else if was_grounded {
            let speed = if sprinting {
                tuning.sprint_speed
            } else {
                tuning.walk_speed
            };
            pilot.velocity.x = wish.x * speed;
            pilot.velocity.z = wish.z * speed;
            if input.jump {
                pilot.velocity.y = tuning.jump_velocity;
                pilot.traversal = TraversalState::Airborne;
                jumped_this_tick = true;
            }
        } else {
            // Preserve airborne momentum (Source/Titanfall style): only add velocity along wish
            // up to max_air_speed so wall-kick horizontal launches carry across gaps cleanly.
            if has_move {
                let max_air_speed = if sprinting {
                    tuning.sprint_speed
                } else {
                    tuning.walk_speed
                };
                let proj = Vec3::new(pilot.velocity.x, 0.0, pilot.velocity.z).dot(wish);
                let add_speed = (max_air_speed - proj).max(0.0);
                if add_speed > 0.0 {
                    let accel = (AIR_ACCEL * dt).min(add_speed);
                    pilot.velocity.x += wish.x * accel;
                    pilot.velocity.z += wish.z * accel;
                }
            }
            if input.jump && pilot.double_jump_available {
                pilot.velocity.y = tuning.double_jump_velocity;
                pilot.double_jump_available = false;
                jumped_this_tick = true;
            }
            let floor_below = queries.cast_ray(
                &Ray::new(
                    Vector::new(pilot.feet_pos.x, pilot.feet_pos.y + 0.15, pilot.feet_pos.z),
                    Vector::new(0.0, -1.0, 0.0),
                ),
                WALL_RUN_MIN_CLEARANCE + 0.15,
                true,
            );
            if !jumped_this_tick
                && floor_below.is_none()
                && input.move_forward > 0.1
                && horiz_speed >= tuning.walk_speed * 0.65
                && let Some(wall_normal) = probe_wall_run(
                    &queries,
                    pilot.feet_pos,
                    pilot.yaw,
                    &tuning,
                    pilot.last_kicked_wall_normal,
                )
            {
                let tangent = wall_run_tangent(wall_normal, forward);
                let horiz = tangent * tuning.wall_run_speed;
                pilot.velocity.x = horiz.x;
                pilot.velocity.z = horiz.z;
                pilot.velocity.y = (pilot.velocity.y * 0.35).clamp(0.5, 1.8);
                pilot.traversal = TraversalState::WallRunning { wall_normal };
                pilot.wall_run_timer = 0.0;
                pilot.double_jump_available = true;
                wall_running_this_tick = true;
                if pilot
                    .last_kicked_wall_normal
                    .is_some_and(|prev| prev.dot(wall_normal) < 0.25)
                {
                    pilot.last_kicked_wall_normal = None;
                }
            } else if !was_grounded
                && input.move_forward > 0.1
                && let Some(new_mantle) =
                    probe_ledge_mantle(&queries, pilot.feet_pos, forward, horiz_vel, &tuning)
            {
                pilot.mantle = Some(new_mantle);
                pilot.traversal = TraversalState::Mantling;
                pilot.velocity = Vec3::ZERO;
                pilot.grounded = false;
                pilot.sprinting = false;
                pilot.wall_run_timer = 0.0;
                pilot.last_kicked_wall_normal = None;
                pilot.grapple_timer = 0.0;
                *self
                    .ecs
                    .get::<&mut PilotComponent>(self.pilot_entity)
                    .expect("pilot entity exists") = pilot;
                self.tick += 1;
                return;
            }
        }

        if !jumped_this_tick && !wall_running_this_tick && !grappling_this_tick {
            pilot.velocity.y -= tuning.gravity * dt;
        }

        let active_half_height = if pilot.traversal == TraversalState::Sliding {
            tuning.slide_capsule_half_height
        } else {
            tuning.capsule_half_height
        };
        let desired = Vector::new(
            pilot.velocity.x * dt,
            pilot.velocity.y * dt,
            pilot.velocity.z * dt,
        );
        let half_center_offset = active_half_height + tuning.capsule_radius;
        let capsule_center = pilot.feet_pos + Vec3::Y * half_center_offset;
        let capsule = Capsule::new_y(active_half_height, tuning.capsule_radius);
        let start_pose = Pose::from_translation(Vector::new(
            capsule_center.x,
            capsule_center.y,
            capsule_center.z,
        ));

        let moved = self
            .controller
            .move_shape(dt, &queries, &capsule, &start_pose, desired, |_| {});

        let applied = Vec3::new(moved.translation.x, moved.translation.y, moved.translation.z);
        pilot.feet_pos += applied;
        pilot.grounded = moved.grounded && !grappling_this_tick;

        if grappling_this_tick {
            // Detach with a slight upward crest if geometry blocks reel motion after startup.
            if pilot.grapple_timer > 0.15 && applied.length() < dt * 0.5 {
                pilot.traversal = TraversalState::Airborne;
                pilot.grapple_timer = 0.0;
                pilot.velocity = Vec3::Y * 4.0;
            }
        } else if pilot.grounded && !jumped_this_tick {
            pilot.double_jump_available = true;
            pilot.wall_run_timer = 0.0;
            pilot.last_kicked_wall_normal = None;
            if pilot.velocity.y < 0.0 {
                pilot.velocity.y = 0.0;
            }
            if pilot.traversal != TraversalState::Sliding {
                pilot.traversal = TraversalState::Grounded;
            }
        } else if !wall_running_this_tick {
            if pilot.velocity.y > 0.0 && applied.y < desired.y * 0.25 {
                pilot.velocity.y = 0.0;
            }
            if pilot.traversal != TraversalState::Sliding {
                pilot.traversal = TraversalState::Airborne;
            }
        }

        let target_eye = if pilot.traversal == TraversalState::Sliding {
            tuning.slide_eye_height
        } else {
            tuning.eye_height
        };
        pilot.eye_offset_y += (target_eye - pilot.eye_offset_y) * (1.0 - (-16.0 * dt).exp());
        let target_roll = match pilot.traversal {
            TraversalState::WallRunning { wall_normal } => {
                let side = right.dot(wall_normal);
                if side.abs() > 0.05 {
                    side.signum() * tuning.wall_run_roll_rad
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        pilot.roll += (target_roll - pilot.roll) * (1.0 - (-12.0 * dt).exp());
        pilot.sprinting = sprinting && has_move && pilot.traversal == TraversalState::Grounded;

        *self
            .ecs
            .get::<&mut PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists") = pilot;
        self.tick += 1;
    }

    pub fn snapshot(&self) -> PilotSnapshot {
        let pilot = self
            .ecs
            .get::<&PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
        let grapple_target = match pilot.traversal {
            TraversalState::Grappling { target, .. } => Some(target),
            _ => None,
        };
        PilotSnapshot {
            position: pilot.feet_pos,
            eye_position: pilot.feet_pos + Vec3::Y * pilot.eye_offset_y,
            velocity: pilot.velocity,
            yaw: pilot.yaw,
            pitch: pilot.pitch,
            roll: pilot.roll,
            grounded: pilot.grounded,
            sprinting: pilot.sprinting,
            traversal: pilot.traversal,
            double_jump_available: pilot.double_jump_available,
            grapple_target,
            weapon: pilot.weapon,
            recoil_pitch_offset: pilot.recoil_pitch_offset,
            slide_ready: pilot.slide_cooldown <= 0.0,
            active_frame_id: pilot.active_frame_id,
            has_lantern_core: pilot.carried_core.is_some(),
            camera_mode: pilot.camera_mode,
            tick: self.tick,
        }
    }

    fn try_boot_or_embark_frame(&mut self, pilot: &mut PilotComponent, frame_idx: usize) -> bool {
        if self.frame_combats[frame_idx].downed {
            return false;
        }
        let target_id = self.frames[frame_idx].id;
        if self
            .finale
            .as_ref()
            .is_some_and(|d| d.is_boarding_locked() && d.prototype_frame_id == target_id)
        {
            return false;
        }
        let mut slotted_kind = None;
        let frame = &mut self.frames[frame_idx];
        match frame.power {
            ChassisPowerState::Inert => {
                let Some(core) = pilot.carried_core.take() else {
                    self.frame_events.push(FrameEvent::BootRefusedNoCore {
                        frame_id: frame.id,
                        kind: frame.kind,
                    });
                    return false;
                };
                frame.power = ChassisPowerState::Powered { core };
                slotted_kind = Some(frame.kind);
                self.frame_events.push(FrameEvent::CoreSlotted {
                    frame_id: frame.id,
                    core,
                    kind: frame.kind,
                });
            }
            ChassisPowerState::Powered { .. } => {}
        }
        let docked_core = match frame.power {
            ChassisPowerState::Powered { core } => Some(core),
            ChassisPowerState::Inert => None,
        };
        let frame_id = frame.id;
        let frame_kind = frame.kind;
        frame.occupied_by_pilot = true;
        frame.reset_drive();
        pilot.active_frame_id = Some(frame_id);
        pilot.yaw = frame.yaw;
        pilot.velocity = Vec3::ZERO;
        pilot.traversal = TraversalState::Grounded;
        pilot.mantle = None;
        pilot.grapple_timer = 0.0;
        pilot.roll = 0.0;
        pilot.sprinting = false;
        pilot.feet_pos = frame.position + Vec3::Y * 3.8;
        if let Some(core) = docked_core {
            self.knox.transition_to_piloted(core, frame_id);
        }
        if let Some(kind) = slotted_kind {
            self.emit_knox_bark(KnoxBarkTrigger::ChassisTransfer(kind));
        }
        self.frame_events.push(FrameEvent::PilotEmbarked {
            frame_id,
            kind: frame_kind,
        });
        true
    }

    fn step_active_frame(
        &mut self,
        pilot: &mut PilotComponent,
        frame_id: u32,
        input: PilotInput,
        wish: Vec3,
        forward: Vec3,
        dt: f32,
    ) {
        self.step_fx_timers(dt);
        self.step_debris_and_hazards(dt);
        pilot.weapon.fire_cooldown = (pilot.weapon.fire_cooldown - dt).max(0.0);
        pilot.weapon.recoil_kick *= (-18.0 * dt).exp();
        pilot.recoil_pitch_offset *= (-10.0 * dt).exp();

        let Some(frame_idx) = self.frames.iter().position(|f| f.id == frame_id) else {
            pilot.active_frame_id = None;
            return;
        };

        if input.eject {
            let ft = self.frame_tuning.clone();
            let frame = &mut self.frames[frame_idx];
            let frame_pos = frame.position;
            frame.occupied_by_pilot = false;
            frame.velocity.x = 0.0;
            frame.velocity.z = 0.0;
            frame.reset_drive();
            if let ChassisPowerState::Powered { core } = frame.power {
                self.knox.transition_to_autonomous(core, frame_id, frame_pos);
            }
            pilot.active_frame_id = None;
            pilot.feet_pos = frame_pos + Vec3::Y * 5.8 - forward * 0.8;
            let launch_velocity = Vec3::Y * ft.eject_up_velocity - forward * ft.eject_back_velocity;
            pilot.velocity = launch_velocity;
            pilot.grounded = false;
            pilot.double_jump_available = true;
            pilot.traversal = TraversalState::Airborne;
            pilot.roll = 0.0;
            self.frame_events.push(FrameEvent::PilotEjected {
                frame_id,
                launch_velocity,
            });
            return;
        }

        let ft = self.frame_tuning.clone();
        let mut frame = self.frames[frame_idx];
        let variant = self.frame_variants.spec(frame.kind).clone();
        frame.update_lift(input, dt);
        frame.hop_cooldown = (frame.hop_cooldown - dt).max(0.0);
        frame.yaw = pilot.yaw;

        if frame.kind == FrameModelKind::Prototype
            && let Some(tr) = frame.overdrive.tick(input.activate_overdrive, dt)
        {
            match tr {
                crate::frame::OverdriveTransition::Activated => self
                    .frame_events
                    .push(FrameEvent::OverdriveActivated { frame_id }),
                crate::frame::OverdriveTransition::Cooled => self
                    .frame_events
                    .push(FrameEvent::OverdriveCooled { frame_id }),
            }
        }
        if frame.drive(&variant, input, wish, pilot.pitch, dt) {
            self.frame_events.push(FrameEvent::BoostDashed { frame_id });
        }

        let mut hopped_this_tick = false;
        if frame.air_dashing() {
            self.limit_airspace(&mut frame, dt);
        } else if frame.flying() {
            self.fly_spectre(&mut frame, input, dt);
        } else if input.jump && frame.grounded && frame.hop_cooldown <= 0.0 {
            frame.velocity.y = variant.hop_velocity;
            frame.hop_cooldown = ft.hop_cooldown;
            frame.grounded = false;
            hopped_this_tick = true;
            self.frame_events
                .push(FrameEvent::ThrusterHopped { frame_id });
        } else {
            frame.velocity.y -= ft.gravity * dt;
        }

        self.prepare_melee(frame_idx, &mut frame, input, dt);
        let half_center_offset = ft.capsule_half_height + ft.capsule_radius;
        let center = frame.position + Vec3::Y * half_center_offset;
        let capsule = Capsule::new_y(ft.capsule_half_height, ft.capsule_radius);
        let start_pose = Pose::from_translation(Vector::new(center.x, center.y, center.z));
        let desired = Vector::new(
            frame.velocity.x * dt,
            frame.velocity.y * dt,
            frame.velocity.z * dt,
        );
        let dispatcher = DefaultQueryDispatcher;
        // A deliberate swing must meet the wall before the automatic ram can remove it.
        let trample = self.melee_pose().is_none()
            && self.cover_enabled()
            && (frame.velocity.with_y(0.0).length_squared() > 0.01 || frame.velocity.y < -2.0);
        let breach = frame.kind == FrameModelKind::IronwallSapper;
        // Resolve contact against the full scene first, so a wall between a
        // Frame and a crate protects that crate. Repeat only when a collider
        // was removed, using the original desired motion and the original pose.
        let moved = loop {
            let queries = self.query_pipeline(&dispatcher);
            let mut contact = None;
            let moved = self.frame_controller.move_shape(
                dt,
                &queries,
                &capsule,
                &start_pose,
                desired,
                |collision| {
                    if trample
                        && contact.is_none()
                        && collision.hit.normal1.dot(desired.normalize_or_zero())
                            < -cover::MIN_RAM_ALIGNMENT
                        && self.cover.can_break(collision.handle, breach)
                    {
                        let point = collision.hit.witness1;
                        contact = Some((collision.handle, Vec3::new(point.x, point.y, point.z)));
                    }
                },
            );
            if !contact.is_some_and(|(handle, point)| {
                self.break_cover(
                    handle,
                    point,
                    frame.velocity.with_y(0.).normalize_or(Vec3::NEG_Y),
                    true,
                )
            }) {
                break moved;
            }
        };
        let applied = Vec3::new(moved.translation.x, moved.translation.y, moved.translation.z);
        frame.position += applied;
        let was_grounded = frame.grounded;
        frame.grounded = moved.grounded && !hopped_this_tick;
        frame.resolve_air_dash(applied, dt, was_grounded);
        if frame.grounded && frame.flying() && frame.velocity.y <= 0. {
            frame.lift_hold = 0.;
        }
        if (frame.grounded && frame.velocity.y < 0.0)
            || (frame.velocity.y > 0.0 && applied.y < desired.y * 0.25)
        {
            frame.velocity.y = 0.0;
        }

        self.frames[frame_idx] = frame;
        self.frame_combats[frame_idx].position = frame.position;
        self.frame_combats[frame_idx].yaw = frame.yaw;
        let bashing = self.melee_pose().is_some_and(|pose| {
            pose.kind == MeleeKind::Bash && pose.phase < 0.65
        });
        self.frame_combats[frame_idx].shield_raised = (input.shield_block || bashing)
            && self.belt_tool_pose().is_none()
            && self.frame_combats[frame_idx].has_offhand_shield
            && !self.frame_combats[frame_idx].limb(LimbSocket::LeftArm).severed;
        self.resolve_melee(frame, forward, dt);

        // Solve ground tilt and analytic two-bone IK toward the crosshair convergence point.
        let aim_point = self
            .compute_frame_camera_at(frame.position, pilot.yaw, pilot.pitch, pilot.camera_mode)
            .map(|c| c.aim_point)
            .unwrap_or_else(|| {
                frame.position + Vec3::Y * 5.0 + look_direction(pilot.yaw, pilot.pitch) * 60.0
            });
        self.step_frame_ik(frame_idx, aim_point, dt);

        pilot.feet_pos = frame.position + Vec3::Y * 3.8;
        pilot.velocity = frame.velocity;
        pilot.grounded = frame.grounded;
        pilot.roll = 0.0;
        pilot.sprinting = frame.boosting();

        // Healthy Frame arms pick up dropped handheld weapons directly without replacing the limb.
        if input.interact
            && self.belt_tool_pose().is_none()
            && !self.frame_combats[frame_idx].limb(LimbSocket::RightArm).severed
            && let Some(wpn_idx) = self.nearby_dropped_frame_weapon_index(frame.position)
        {
            let picked = self.dropped_frame_weapons.remove(wpn_idx);
            let dropped = self.frame_combats[frame_idx]
                .primary_weapon
                .replace(picked.kind);
            if let Some(prev) = dropped {
                self.spawn_dropped_frame_weapon(prev, picked.position);
            }
            self.frame_combat_events
                .push(FrameCombatEvent::FrameWeaponPickedUp {
                    frame_id,
                    picked_up: picked.kind,
                    dropped,
                });
            self.emit_knox_bark(KnoxBarkTrigger::WeaponSwap);
        }

        // Manual jettison of an intact arm is blocked.
        if let Some(side) = input.jettison_arm
            && !self.frame_combats[frame_idx].limb(side.socket()).severed
        {
            self.frame_combat_events
                .push(FrameCombatEvent::ArmJettisonBlocked { frame_id, side });
        }

        // Field Grafting: ~1.5s magnetic clamp strictly onto a damaged or destroyed shoulder socket.
        self.step_field_graft(frame_idx, frame.position, input.graft, pilot.graft_held_last_tick, dt);
        pilot.graft_held_last_tick = input.graft;

        let right_severed = self.frame_combats[frame_idx].limb(LimbSocket::RightArm).severed;
        let primary_wpn = self.frame_combats[frame_idx].primary_weapon;
        let fire_spec = primary_wpn.map(|w| self.frame_tuning.weapon_spec(w));
        let trigger_ok = match fire_spec.as_ref() {
            Some(spec) if spec.automatic => input.fire,
            Some(_) => input.fire && !pilot.fire_held_last_tick,
            None => input.fire && !pilot.fire_held_last_tick,
        };
        if trigger_ok
            && self.melee_pose().is_none()
            && self.belt_tool_pose().is_none()
            && pilot.weapon.fire_cooldown <= 0.0
        {
            if right_severed || fire_spec.is_none() {
                self.frame_combat_events
                    .push(FrameCombatEvent::PrimaryWeaponOffline { frame_id });
            } else if let Some(spec) = fire_spec {
                pilot.weapon.fire_cooldown =
                    spec.fire_interval / self.frames[frame_idx].overdrive.fire_rate_mult();
                let muzzle = self.frame_combats[frame_idx].right_arm_pose.wrist;
                let aim_dir = self
                    .compute_frame_camera(frame_id, pilot.yaw, pilot.pitch, pilot.camera_mode)
                    .map(|c| c.weapon_aim_dir)
                    .unwrap_or(self.frame_combats[frame_idx].right_arm_pose.aim_dir);
                let trace =
                    self.trace_combat_targets(muzzle, aim_dir, spec.max_range, Some(frame_id));
                let end = muzzle + aim_dir * trace.distance;
                let contact = self.shot_contact(&trace);
                let hit_target = if let Some((handle, _)) = trace.scenery
                    && trace.distance < spec.max_range
                {
                    self.frame_shot_breaks_cover(handle, end, aim_dir, spec.kind)
                } else {
                    self.cover.rail_hits = None;
                    self.apply_ranged_hit(trace.target, spec.damage, muzzle, None)
                };
                let tracer_weapon = frame_weapon_tracer(spec.kind);
                self.tracers.push(TracerSnapshot {
                    start: muzzle,
                    end,
                    age: 0.0,
                    lifetime: TRACER_LIFETIME_SEC,
                    hit_target,
                    weapon: tracer_weapon,
                });
                self.events.push(CombatEvent::WeaponFired {
                    weapon: tracer_weapon,
                    origin: muzzle,
                    muzzle,
                    end,
                    contact,
                    hit_target,
                });
            }
        }
        pilot.fire_held_last_tick = input.fire;
    }

    fn step_unoccupied_frames(&mut self, dt: f32) {
        let ft = self.frame_tuning.clone();
        let half_center_offset = ft.capsule_half_height + ft.capsule_radius;
        let capsule = Capsule::new_y(ft.capsule_half_height, ft.capsule_radius);
        for i in 0..self.frames.len() {
            let mut frame = self.frames[i];
            let is_knox_auto = self.knox.is_autonomous_frame(frame.id);
            if frame.occupied_by_pilot
                || is_knox_auto
                || (frame.grounded && frame.velocity.y.abs() < 1e-3)
                || self
                    .autonomous_routes
                    .get(&frame.id)
                    .is_some_and(|r| r.tick == self.tick)
                || self.skirmish.as_ref().is_some_and(|d| {
                    d.outcome == MatchOutcome::InProgress
                        && !self.frame_combats[i].downed
                        && d.bot_frames.iter().any(|b| b.frame_id == frame.id)
                })
            {
                continue;
            }
            frame.velocity.x = 0.0;
            frame.velocity.z = 0.0;
            frame.velocity.y -= ft.gravity * dt;
            let center = frame.position + Vec3::Y * half_center_offset;
            let start_pose = Pose::from_translation(Vector::new(center.x, center.y, center.z));
            let desired = Vector::new(0.0, frame.velocity.y * dt, 0.0);
            let dispatcher = DefaultQueryDispatcher;
            let queries = self.query_pipeline(&dispatcher);
            let moved =
                self.frame_controller
                    .move_shape(dt, &queries, &capsule, &start_pose, desired, |_| {});
            let applied = Vec3::new(moved.translation.x, moved.translation.y, moved.translation.z);
            frame.position += applied;
            frame.grounded = moved.grounded;
            if frame.grounded && frame.velocity.y < 0.0 {
                frame.velocity.y = 0.0;
            }
            self.frames[i] = frame;
            self.frame_combats[i].position = frame.position;
            self.frame_combats[i].yaw = frame.yaw;
            let (forward, _) = yaw_basis(frame.yaw);
            self.step_frame_ik(i, frame.position + Vec3::Y * 5.0 + forward * 40.0, dt);
        }
    }

    fn set_knox_posture(&mut self, posture: KnoxPosture) {
        let guard_anchor = match (posture, self.knox.state()) {
            (KnoxPosture::Guard, KnoxCoreState::AutonomousFrame { frame_id, .. }) => self
                .frames
                .iter()
                .find(|f| f.id == frame_id)
                .map(|frame| {
                    self.nav_maps
                        .as_ref()
                        .and_then(|n| n.frame.nearest_point(frame.position))
                        .unwrap_or(frame.position)
                }),
            _ => None,
        };
        if !self.knox.apply_posture_order(posture, guard_anchor) {
            return;
        }
        self.knox_events.push(KnoxEvent::PostureChanged { posture });
        self.emit_knox_bark(KnoxBarkTrigger::PostureOrder(posture));
    }

    fn knox_controls_frame(&self, frame_id: u32) -> bool {
        self.knox.controls_frame(frame_id)
    }

    fn emit_knox_bark(&mut self, trigger: KnoxBarkTrigger) {
        if let Some(ev) = self.knox.try_emit_bark(&self.knox_barks, trigger) {
            self.knox_bark_events.push(ev);
        }
    }

    fn step_knox_autonomous(&mut self, pilot_pos: Vec3, pilot_grounded: bool, dt: f32) {
        let KnoxCoreState::AutonomousFrame {
            frame_id, posture, ..
        } = self.knox.state()
        else {
            return;
        };
        let Some(frame_idx) = self.frames.iter().position(|f| f.id == frame_id) else {
            return;
        };
        if self.frame_combats[frame_idx].downed {
            return;
        }
        let ft = self.frame_tuning.clone();
        let mut frame = self.frames[frame_idx];

        // Trigger PilotFlank bark (cooldown controlled by knox_barks.ron).
        if pilot_grounded && pilot_pos.y >= KNOX_FLANK_MIN_Y {
            self.emit_knox_bark(KnoxBarkTrigger::PilotFlank);
        }
        self.knox.contact = self.choose_knox_contact(frame, pilot_pos, posture);
        let target_pos = self.knox.contact.map(|contact| contact.point);

        // Determine navigation goal and steer on the 7.0m Frame navmap.
        let (raw_goal, standoff) = if posture == KnoxPosture::Suppress
            && target_pos.is_none()
            && let Some(d) = self.skirmish.as_ref().filter(|d|
                !d.multiplayer_managed && d.outcome == MatchOutcome::InProgress && d.squad_ordered)
        {
            (d.zone_pos(d.ordered_objective), 8.)
        } else {
            self.knox.navigation_goal(posture, frame.position, pilot_pos, target_pos)
        };

        // Raise off-hand shield in Guard when Chassis armor damage accumulates.
        self.frame_combats[frame_idx].shield_raised = posture == KnoxPosture::Guard
            && frame.hull_damage_ratio > KNOX_SHIELD_DAMAGE_RATIO
            && self.frame_combats[frame_idx].has_offhand_shield
            && !self.frame_combats[frame_idx].limb(LimbSocket::LeftArm).severed;

        // Some Sector maps have disconnected walkable islands. Keep following
        // the detour until arrival so a partial baked path cannot undo it.
        let spec = self.frame_variants.spec(frame.kind);
        let walk = spec.walk_speed * frame.mobility.walk * 0.9;
        let mut motion = Vec3::ZERO;
        frame.ground_boost = false;
        if let Some(goal) = raw_goal
            && (goal - frame.position).with_y(0.0).length() > standoff
        {
            let gap = (goal - frame.position).with_y(0.).length() - standoff;
            let can_close = frame.grounded
                && matches!(posture, KnoxPosture::Follow | KnoxPosture::Embark)
                && self.stagger(frame_id) <= 0.
                && self.skirmish.as_ref().is_some_and(|d|
                    d.concord() && d.scripted_objective.is_none() && d.outcome == MatchOutcome::InProgress);
            let move_speed = if can_close {
                let boost = spec.dash_speed * frame.mobility.dash;
                walk + (boost - walk) * ((gap - 4.) / 7.).clamp(0., 1.)
            } else {
                walk
            };
            if self.nav_maps.is_some() && !self.autonomous_routes.contains_key(&frame_id) {
                motion = self.knox.steer_toward(
                    frame.position,
                    raw_goal,
                    standoff,
                    self.nav_maps.as_ref(),
                ) * move_speed;
            }
            if motion == Vec3::ZERO {
                motion = self.partner_motion(frame, goal, standoff, dt, move_speed);
            }
        } else {
            self.autonomous_routes.remove(&frame_id);
        }
        self.sweep_frame(&mut frame, motion, dt);
        frame.ground_boost = frame.grounded && motion.length() > walk + 0.1
            && frame.velocity.with_y(0.).length() > walk + 0.1;
        if frame.velocity.with_y(0.0).length() < motion.length() * 0.25 {
            self.autonomous_routes.entry(frame_id).or_default();
        }
        let wish_horiz = motion.normalize_or_zero();

        // Only report ready to embark when Pilot is actually within physical embark range.
        let pilot_dx = frame.position.x - pilot_pos.x;
        let pilot_dz = frame.position.z - pilot_pos.z;
        let pilot_horiz = (pilot_dx * pilot_dx + pilot_dz * pilot_dz).sqrt();
        let pilot_dy = (frame.position.y - pilot_pos.y).abs();
        self.knox.set_embark_ready(
            posture == KnoxPosture::Embark && pilot_horiz <= ft.embark_range && pilot_dy <= 6.2,
        );

        // Rotate Chassis yaw toward threat (when engaging) or travel direction.
        let look_target = match posture {
            KnoxPosture::Suppress | KnoxPosture::Hold | KnoxPosture::Guard => target_pos
                .map(|p| p - frame.position)
                .or_else(|| (wish_horiz.length_squared() > 0.01).then_some(wish_horiz)),
            KnoxPosture::Follow | KnoxPosture::Embark => (wish_horiz.length_squared() > 0.01)
                .then_some(wish_horiz)
                .or_else(|| target_pos.map(|p| p - frame.position)),
        };
        if let Some(dir) = look_target {
            let horiz = Vec3::new(dir.x, 0.0, dir.z);
            if horiz.length_squared() > 1e-4 {
                let desired_yaw = (-horiz.x).atan2(-horiz.z);
                let diff = (desired_yaw - frame.yaw + std::f32::consts::PI)
                    .rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI;
                let max_step = KNOX_YAW_TURN_RATE * dt;
                frame.yaw += diff.clamp(-max_step, max_step);
            }
        }

        self.frames[frame_idx] = frame;
        self.frame_combats[frame_idx].position = frame.position;
        self.frame_combats[frame_idx].yaw = frame.yaw;

        let (forward, _) = yaw_basis(frame.yaw);
        let aim_point = target_pos.unwrap_or_else(|| frame.position + Vec3::Y * 5.0 + forward * 30.0);
        self.step_frame_ik(frame_idx, aim_point, dt);
        self.fire_knox_weapon(frame_idx, pilot_pos);
    }

    fn step_frame_ik(&mut self, frame_idx: usize, aim_point: Vec3, dt: f32) {
        let frame = self.frames[frame_idx];
        let ft = self.frame_tuning.clone();
        let dispatcher = DefaultQueryDispatcher;
        let queries = self.environment_query_pipeline(&dispatcher);
        let sampled_n =
            sample_ground_normal(&queries, frame.position, ft.capsule_radius).unwrap_or(Vec3::Y);

        let combat = &mut self.frame_combats[frame_idx];
        let ground_alpha = 1.0 - (-10.0 * dt).exp();
        combat.ground_normal = combat
            .ground_normal
            .lerp(sampled_n, ground_alpha)
            .normalize_or(Vec3::Y);

        let tilt_rot = combat.tilt_rotation();
        let dims = FrameRigDimensions::for_kind(combat.kind);
        let right_dims = FrameRigDimensions::for_kind(combat.limb(LimbSocket::RightArm).origin_kind);
        let left_dims = FrameRigDimensions::for_kind(combat.limb(LimbSocket::LeftArm).origin_kind);
        let (forward, right) = yaw_basis(combat.yaw);
        let up = combat.ground_normal;

        // Right (aiming) arm two-bone IK using donor bone lengths for cross-chassis grafts.
        let r_shoulder = combat.position + tilt_rot * dims.right_shoulder;
        let desired_aim = (aim_point - r_shoulder).normalize_or(forward);
        let track_alpha = 1.0 - (-ft.ik_track_rate * dt).exp();
        combat.smoothed_aim_dir = combat
            .smoothed_aim_dir
            .lerp(desired_aim, track_alpha)
            .normalize_or(desired_aim);
        let r_l1 = right_dims.upper_arm_len(ArmSide::Right);
        let r_l2 = right_dims.forearm_len(ArmSide::Right);
        let r_reach = ((r_l1 + r_l2) * 0.92).min((aim_point - r_shoulder).length().max(0.6));
        let r_target = r_shoulder + combat.smoothed_aim_dir * r_reach;
        let r_pole = (right * 0.35 - up * 0.85).normalize_or(Vec3::NEG_Y);
        let (r_elbow, r_wrist) = solve_two_bone_ik(r_shoulder, r_target, r_pole, r_l1, r_l2);
        combat.right_arm_pose = ArmPoseSnapshot {
            shoulder: r_shoulder,
            elbow: r_elbow,
            wrist: r_wrist,
            aim_dir: combat.smoothed_aim_dir,
        };

        // Left (off-hand / shield) arm ready pose using donor bone lengths for cross-chassis grafts.
        let l_shoulder = combat.position + tilt_rot * dims.left_shoulder;
        let l_l1 = left_dims.upper_arm_len(ArmSide::Left);
        let l_l2 = left_dims.forearm_len(ArmSide::Left);
        let l_target = if combat.shield_raised && combat.has_offhand_shield {
            l_shoulder + forward * ((l_l1 + l_l2) * 0.65) + right * 0.55 + up * 0.15
        } else {
            l_shoulder + forward * ((l_l1 + l_l2) * 0.62) - right * 0.18 - up * 0.32
        };
        let l_pole = (-right * 0.55 - up * 0.80).normalize_or(Vec3::NEG_Y);
        let (l_elbow, l_wrist) = solve_two_bone_ik(l_shoulder, l_target, l_pole, l_l1, l_l2);
        combat.left_arm_pose = ArmPoseSnapshot {
            shoulder: l_shoulder,
            elbow: l_elbow,
            wrist: l_wrist,
            aim_dir: forward,
        };
    }

    fn step_field_graft(
        &mut self,
        frame_idx: usize,
        frame_pos: Vec3,
        graft_held: bool,
        graft_held_last_tick: bool,
        dt: f32,
    ) {
        let frame_id = self.frames[frame_idx].id;
        if !graft_held {
            self.frame_combats[frame_idx].active_graft = None;
            return;
        }
        let max_range = self.frame_tuning.field_graft_range;
        let duration = self.frame_tuning.field_graft_duration;

        if let Some(mut active) = self.frame_combats[frame_idx].active_graft {
            let debris_pos = self
                .severed_debris
                .iter()
                .find(|d| d.id == active.debris_id)
                .map(|d| d.position);
            let still_in_range = debris_pos.is_some_and(|p| {
                within_planar_and_vertical(frame_pos, p, max_range + 0.8, 6.2).is_some()
            });
            if !still_in_range {
                self.frame_combats[frame_idx].active_graft = None;
                return;
            }
            active.elapsed += dt;
            if active.elapsed >= active.duration {
                self.complete_field_graft(frame_idx, active);
            } else {
                self.frame_combats[frame_idx].active_graft = Some(active);
            }
            return;
        }

        let Some(debris_idx) = self.select_graft_debris_index(frame_idx, frame_pos) else {
            return;
        };
        let debris = self.severed_debris[debris_idx];
        let Some(side) = debris.salvageable_arm else {
            return;
        };
        if self.frame_combats[frame_idx].limb(side.socket()).is_intact_full() {
            if !graft_held_last_tick {
                self.frame_combat_events
                    .push(FrameCombatEvent::FieldGraftBlockedIntactArm { frame_id, side });
            }
            return;
        }

        self.frame_combats[frame_idx].active_graft = Some(ActiveGraftSnapshot {
            debris_id: debris.id,
            side,
            elapsed: dt,
            duration,
            origin_kind: debris.origin_kind,
        });
        self.frame_combat_events
            .push(FrameCombatEvent::FieldGraftStarted {
                frame_id,
                debris_id: debris.id,
                side,
            });
    }

    fn complete_field_graft(&mut self, frame_idx: usize, active: ActiveGraftSnapshot) {
        let frame_id = self.frames[frame_idx].id;
        let frame_pos = self.frames[frame_idx].position;
        self.frame_combats[frame_idx].active_graft = None;

        let Some(pos) = self
            .severed_debris
            .iter()
            .position(|d| d.id == active.debris_id)
        else {
            return;
        };
        let debris = self.severed_debris.remove(pos);
        if let Some(handle) = self.debris_bodies.remove(&debris.id) {
            self.remove_rigid_body(handle);
        }

        let target_socket = active.side.socket();
        let restored_armor = debris.remaining_armor.clamp(1.0, debris.max_armor.max(1.0));
        {
            let combat = &mut self.frame_combats[frame_idx];
            let limb = combat.limb_mut(target_socket);
            limb.severed = false;
            limb.origin_kind = debris.origin_kind;
            limb.max_durability = debris.max_armor.max(1.0);
            limb.durability = restored_armor;
        }

        // Consistently adopt mounted weapon or shield from the grafted limb, dropping any displaced weapon.
        let (adopted_weapon, adopted_shield) = match active.side {
            ArmSide::Right => {
                if let Some(prev_wpn) = self.frame_combats[frame_idx].primary_weapon.take()
                    && Some(prev_wpn) != debris.mounted_weapon
                {
                    self.spawn_dropped_frame_weapon(
                        prev_wpn,
                        frame_pos + Vec3::new(1.4, 0.35, 0.0),
                    );
                }
                self.frame_combats[frame_idx].primary_weapon = debris.mounted_weapon;
                (debris.mounted_weapon, false)
            }
            ArmSide::Left => {
                self.frame_combats[frame_idx].has_offhand_shield = debris.mounted_shield;
                if !debris.mounted_shield {
                    self.frame_combats[frame_idx].shield_raised = false;
                }
                (None, debris.mounted_shield)
            }
        };

        self.socket_hazards
            .retain(|h| !(h.frame_id == frame_id && h.socket == target_socket));

        self.frame_combat_events
            .push(FrameCombatEvent::FieldGraftCompleted {
                frame_id,
                side: active.side,
                origin_kind: debris.origin_kind,
                restored_armor,
                weapon: adopted_weapon,
                shield: adopted_shield,
            });
    }

    fn remove_rigid_body(&mut self, handle: RigidBodyHandle) {
        self.physics.bodies.remove(
            handle,
            &mut self.physics.islands,
            &mut self.physics.colliders,
            &mut self.physics.impulse_joints,
            &mut self.physics.multibody_joints,
            &mut self.physics.soft_bodies,
            true,
        );
    }

    fn step_fx_timers(&mut self, dt: f32) {
        for broken in &mut self.cover.broken {
            broken.age += dt;
        }
        for tracer in &mut self.tracers {
            tracer.age += dt;
        }
        self.tracers.retain(|t| t.age < t.lifetime);
        for dummy in &mut self.dummies {
            dummy.hit_flash = (dummy.hit_flash - dt).max(0.0);
            if dummy.destroyed {
                dummy.destroyed_age += dt;
            }
        }
    }

    fn step_debris_and_hazards(&mut self, dt: f32) {
        if !self.debris_bodies.is_empty() {
            self.physics.integration_parameters.dt = dt;
            self.physics.step();
            for debris in &mut self.severed_debris {
                if let Some(&handle) = self.debris_bodies.get(&debris.id)
                    && let Some(rb) = self.physics.bodies.get(handle)
                {
                    let t = rb.translation();
                    let r = rb.rotation();
                    let lv = rb.linvel();
                    let av = rb.angvel();
                    debris.position = Vec3::new(t.x, t.y, t.z);
                    debris.rotation = Quat::from_xyzw(r.x, r.y, r.z, r.w).normalize();
                    debris.linear_velocity = Vec3::new(lv.x, lv.y, lv.z);
                    debris.angular_velocity = Vec3::new(av.x, av.y, av.z);
                }
            }
        }
        for hazard in &mut self.socket_hazards {
            hazard.age += dt;
            if let Some(combat) = self
                .frame_combats
                .iter()
                .find(|c| c.frame_id == hazard.frame_id)
            {
                hazard.world_pos = combat.position + combat.tilt_rotation() * hazard.local_offset;
            }
        }
    }

    fn raycast_combat_targets(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_range: f32,
        exclude_frame_id: Option<u32>,
    ) -> (f32, Option<CombatHitTarget>) {
        let trace = self.trace_combat_targets(origin, dir, max_range, exclude_frame_id);
        (trace.distance, trace.target)
    }

    fn trace_combat_targets(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_range: f32,
        exclude_frame_id: Option<u32>,
    ) -> CombatTrace {
        let mut trace = self.raycast_world_and_dummies(origin, dir, max_range);

        // Also test per-limb local OBBs on all non-downed Tactical Frames except the shooter.
        for combat in &self.frame_combats {
            if combat.downed || exclude_frame_id == Some(combat.frame_id) {
                continue;
            }
            let inv_rot = combat.tilt_rotation().inverse();
            let local_o = inv_rot * (origin - combat.position);
            let local_d = (inv_rot * dir).normalize_or(Vec3::NEG_Z);
            for socket in LimbSocket::ALL {
                if combat.limb(socket).severed {
                    continue;
                }
                let (center, half) = limb_local_bounds(combat.kind, socket);
                if let Some(toi) = ray_aabb_toi(
                    local_o,
                    local_d,
                    center - half,
                    center + half,
                    trace.distance,
                ) {
                    trace.distance = toi;
                    trace.target = Some(CombatHitTarget::FrameLimb {
                        frame_id: combat.frame_id,
                        socket,
                    });
                }
            }
        }
        // Test alive Infantry bot capsules (1.8m tall) when skirmish is enabled.
        if let Some(director) = &self.skirmish {
            for (idx, inf) in director.infantry.iter().enumerate() {
                if !inf.snap.alive {
                    continue;
                }
                let min = inf.snap.position + Vec3::new(-0.42, 0.0, -0.42);
                let max = inf.snap.position + Vec3::new(0.42, 1.80, 0.42);
                if let Some(toi) = ray_aabb_toi(origin, dir, min, max, trace.distance) {
                    trace.distance = toi;
                    trace.target = Some(CombatHitTarget::Infantry(idx));
                }
            }
        }
        if trace.target.is_some() {
            trace.scenery = None;
        }
        trace
    }

    fn shot_contact(&self, trace: &CombatTrace) -> Option<ShotContact> {
        match trace.target {
            Some(CombatHitTarget::Dummy(_)) => Some(ShotContact::Dummy),
            Some(CombatHitTarget::Infantry(_)) => Some(ShotContact::Infantry),
            Some(CombatHitTarget::FrameLimb { frame_id, .. }) => {
                let frame = self.frame_combats.iter().find(|c| c.frame_id == frame_id)?;
                Some(if raised_shield(frame) {
                    ShotContact::Shield
                } else {
                    ShotContact::Armor
                })
            }
            None => {
                let (handle, normal) = trace.scenery?;
                let index = self.physics.colliders[handle].user_data;
                Some(ShotContact::Scenery {
                    collider: usize::try_from(index.checked_sub(1)?).ok()?,
                    normal: normal.try_normalize()?,
                })
            }
        }
    }

    fn apply_combat_hit(&mut self, hit: Option<CombatHitTarget>, damage: f32) -> bool {
        match hit {
            Some(CombatHitTarget::Dummy(idx)) => self.apply_dummy_hit(Some(idx), damage),
            Some(CombatHitTarget::FrameLimb { frame_id, socket }) => {
                self.damage_frame_limb(frame_id, socket, damage);
                true
            }
            Some(CombatHitTarget::Infantry(idx)) => self
                .skirmish
                .as_mut()
                .is_some_and(|director| director.damage_infantry(idx, damage)),
            None => false,
        }
    }

    fn raycast_world_and_dummies(&self, origin: Vec3, dir: Vec3, max_range: f32) -> CombatTrace {
        let ray = Ray::new(
            Vector::new(origin.x, origin.y, origin.z),
            Vector::new(dir.x, dir.y, dir.z),
        );
        let dispatcher = DefaultQueryDispatcher;
        let queries = self.query_pipeline(&dispatcher);
        let world = queries.cast_ray_and_get_normal(&ray, max_range, true);
        let world_dist = world
            .as_ref()
            .map_or(max_range, |(_, hit)| hit.time_of_impact);

        let mut closest_dummy: Option<(usize, f32)> = None;
        for (idx, dummy) in self.dummies.iter().enumerate() {
            if dummy.destroyed {
                continue;
            }
            let min = Vec3::new(
                dummy.position.x - dummy.half_extents.x,
                dummy.position.y,
                dummy.position.z - dummy.half_extents.z,
            );
            let max = Vec3::new(
                dummy.position.x + dummy.half_extents.x,
                dummy.position.y + dummy.half_extents.y * 2.0,
                dummy.position.z + dummy.half_extents.z,
            );
            if let Some(toi) = ray_aabb_toi(origin, dir, min, max, world_dist)
                && closest_dummy.is_none_or(|(_, best)| toi < best)
            {
                closest_dummy = Some((idx, toi));
            }
        }
        CombatTrace {
            distance: closest_dummy.map_or(world_dist, |(_, toi)| toi),
            target: closest_dummy.map(|(idx, _)| CombatHitTarget::Dummy(idx)),
            scenery: world.map(|(handle, hit)| {
                let n = hit.normal;
                (handle, Vec3::new(n.x, n.y, n.z))
            }),
        }
    }

    fn apply_dummy_hit(&mut self, hit_idx: Option<usize>, damage: f32) -> bool {
        let Some(idx) = hit_idx else {
            return false;
        };
        let dummy = &mut self.dummies[idx];
        dummy.health = (dummy.health - damage).max(0.0);
        dummy.hit_flash = 0.14;
        self.events.push(CombatEvent::DummyDamaged {
            dummy_id: dummy.id,
            damage,
            remaining_health: dummy.health,
        });
        if dummy.health <= 0.0 {
            dummy.destroyed = true;
            dummy.destroyed_age = 0.0;
            self.events.push(CombatEvent::DummyDestroyed {
                dummy_id: dummy.id,
                position: dummy.position,
            });
        }
        true
    }

    fn step_weapon(&mut self, pilot: &mut PilotComponent, input: PilotInput, dt: f32) {
        self.step_fx_timers(dt);
        self.step_debris_and_hazards(dt);

        pilot.weapon.fire_cooldown = (pilot.weapon.fire_cooldown - dt).max(0.0);
        pilot.weapon.recoil_kick *= (-18.0 * dt).exp();
        pilot.recoil_pitch_offset *= (-10.0 * dt).exp();
        if pilot.recoil_pitch_offset < 1e-4 {
            pilot.recoil_pitch_offset = 0.0;
        }

        if input.interact
            && let Some(idx) = self.nearby_pickup_index(pilot.feet_pos)
        {
            let prev = pilot.weapon;
            let pickup = &mut self.dropped_weapons[idx];
            let equipped_kind = pickup.kind;
            pilot.weapon = WeaponState {
                kind: pickup.kind,
                ammo_in_mag: pickup.ammo_in_mag,
                reserve_ammo: pickup.reserve_ammo,
                reload_remaining: 0.0,
                fire_cooldown: 0.0,
                recoil_kick: 0.0,
            };
            pilot.recoil_pitch_offset = 0.0;
            pilot.fire_held_last_tick = false;

            let prev_spec = self.weapons.spec(prev.kind);
            pickup.kind = prev.kind;
            pickup.display_name = prev_spec.display_name.clone();
            pickup.ammo_in_mag = prev.ammo_in_mag;
            pickup.reserve_ammo = prev.reserve_ammo;
            self.events.push(CombatEvent::WeaponPickedUp {
                equipped: equipped_kind,
                dropped: prev.kind,
            });
            self.emit_knox_bark(KnoxBarkTrigger::WeaponSwap);
            return;
        }

        let spec = self.weapons.spec(pilot.weapon.kind).clone();

        if pilot.weapon.reload_remaining > 0.0 {
            pilot.weapon.reload_remaining = (pilot.weapon.reload_remaining - dt).max(0.0);
            if pilot.weapon.reload_remaining == 0.0 {
                let needed = spec.magazine_size.saturating_sub(pilot.weapon.ammo_in_mag);
                let transfer = needed.min(pilot.weapon.reserve_ammo);
                pilot.weapon.ammo_in_mag += transfer;
                pilot.weapon.reserve_ammo -= transfer;
                self.events.push(CombatEvent::ReloadCompleted {
                    weapon: pilot.weapon.kind,
                    ammo_in_mag: pilot.weapon.ammo_in_mag,
                    reserve_ammo: pilot.weapon.reserve_ammo,
                });
            }
            pilot.fire_held_last_tick = input.fire;
            return;
        }

        let start_reload = input.reload
            && pilot.weapon.ammo_in_mag < spec.magazine_size
            && pilot.weapon.reserve_ammo > 0;
        if start_reload {
            pilot.weapon.reload_remaining = spec.reload_duration;
            self.events.push(CombatEvent::ReloadStarted {
                weapon: pilot.weapon.kind,
            });
            pilot.fire_held_last_tick = input.fire;
            return;
        }

        let trigger_ok = if spec.automatic {
            input.fire
        } else {
            input.fire && !pilot.fire_held_last_tick
        };
        if trigger_ok && pilot.weapon.ammo_in_mag == 0 && pilot.weapon.reserve_ammo > 0 {
            pilot.weapon.reload_remaining = spec.reload_duration;
            self.events.push(CombatEvent::ReloadStarted {
                weapon: pilot.weapon.kind,
            });
        } else if trigger_ok && pilot.weapon.fire_cooldown <= 0.0 && pilot.weapon.ammo_in_mag > 0 {
            pilot.weapon.ammo_in_mag -= 1;
            pilot.weapon.fire_cooldown = spec.fire_interval;
            pilot.weapon.recoil_kick = spec.recoil_kick;

            // Fire along current clamped aim (including existing recoil), then kick recoil upward.
            let eye = pilot.feet_pos + Vec3::Y * pilot.eye_offset_y;
            let shot_pitch = (pilot.pitch + pilot.recoil_pitch_offset).clamp(-1.54, 1.54);
            let dir = look_direction(pilot.yaw, shot_pitch);
            pilot.recoil_pitch_offset = (pilot.recoil_pitch_offset + spec.recoil_pitch).min(0.22);

            let (sin_y, cos_y) = pilot.yaw.sin_cos();
            let right = Vec3::new(cos_y, 0.0, -sin_y);
            let up = right.cross(dir).normalize_or(Vec3::Y);
            let muzzle = eye + dir * 0.60 + right * 0.20 + up * -0.15;

            let trace = self.trace_combat_targets(eye, dir, spec.max_range, None);
            let contact = self.shot_contact(&trace);
            let hit_target = self.apply_ranged_hit(trace.target, spec.damage, eye, None);

            let end = eye + dir * trace.distance;
            self.tracers.push(TracerSnapshot {
                start: muzzle,
                end,
                age: 0.0,
                lifetime: TRACER_LIFETIME_SEC,
                hit_target,
                weapon: pilot.weapon.kind,
            });
            self.events.push(CombatEvent::WeaponFired {
                weapon: pilot.weapon.kind,
                origin: eye,
                muzzle,
                end,
                contact,
                hit_target,
            });
        }
        pilot.fire_held_last_tick = input.fire;
    }

    fn rebuild_scene_colliders(&mut self, scene: &SectorScene) {
        self.cover = cover::Cover::default();
        for handle in self.static_colliders.drain(..) {
            self.physics.colliders.remove(
                handle,
                &mut self.physics.islands,
                &mut self.physics.bodies,
                &mut self.physics.soft_bodies,
                true,
            );
        }

        let has_mill = scene.colliders.iter().any(|c| c.name == "FoundryNorthBay0");
        for (index, sc) in scene.colliders.iter().enumerate() {
            let env_groups = InteractionGroups::new(
                GROUP_ENVIRONMENT,
                Group::ALL,
                InteractionTestMode::And,
            );
            let mut collider = match &sc.spec {
                ColliderSpec::Cuboid {
                    center,
                    rotation,
                    half_extents,
                } => {
                    let q = normalize_quat(*rotation);
                    ColliderBuilder::cuboid(half_extents.x, half_extents.y, half_extents.z)
                        .collision_groups(env_groups)
                        .position(Pose::from_parts(
                            Vector::new(center.x, center.y, center.z),
                            Rotation::from_xyzw(q.x, q.y, q.z, q.w),
                        ))
                        .build()
                }
                ColliderSpec::ConvexHull { vertices } => {
                    let pts: Vec<Vector> =
                        vertices.iter().map(|v| Vector::new(v.x, v.y, v.z)).collect();
                    match ColliderBuilder::convex_hull(&pts) {
                        Some(builder) => builder.collision_groups(env_groups).build(),
                        None => continue,
                    }
                }
                ColliderSpec::Trimesh { vertices, indices } => {
                    let pts: Vec<Vector> =
                        vertices.iter().map(|v| Vector::new(v.x, v.y, v.z)).collect();
                    match ColliderBuilder::trimesh(pts, indices.clone()) {
                        Ok(builder) => builder.collision_groups(env_groups).build(),
                        Err(_) => continue,
                    }
                }
            };
            // Preserve the authored index even when an invalid hull is skipped.
            // Zero is reserved for colliders with no Sector surface.
            collider.user_data = index as u128 + 1;
            let handle = self.physics.colliders.insert(collider);
            self.static_colliders.push(handle);
            self.cover.register(sc, handle, has_mill);
        }

        // Populate broad-phase BVH immediately for query_pipeline calls before stepping physics.
        self.physics.step();
        self.rebuild_obstacles();
    }
}

fn normalize_quat(q: Quat) -> Quat {
    if q.length_squared() > 1e-6 {
        q.normalize()
    } else {
        Quat::IDENTITY
    }
}

pub(crate) fn frame_weapon_tracer(kind: FrameWeaponKind) -> WeaponKind {
    match kind {
        FrameWeaponKind::FrameRailMusket
        | FrameWeaponKind::LonghunterHeavyRailgun
        | FrameWeaponKind::ArbalestLinearCannon => WeaponKind::PilotRailMusket,
        FrameWeaponKind::RangerScatterCarbine
        | FrameWeaponKind::FoundryBreachCannon
        | FrameWeaponKind::CrownHeavyAutocannon
        | FrameWeaponKind::SpectrePulseCarbine
        | FrameWeaponKind::AegisSiegeProjector => WeaponKind::CrownCoilCarbine,
    }
}

fn yaw_basis(yaw: f32) -> (Vec3, Vec3) {
    let (sin_y, cos_y) = yaw.sin_cos();
    (
        Vec3::new(-sin_y, 0.0, -cos_y),
        Vec3::new(cos_y, 0.0, -sin_y),
    )
}

fn sync_frame_hull_ratios(frame: &mut FrameSnapshot, critical_hull_ratio: f32) {
    let ratio = (frame.hull / frame.max_hull.max(1.0)).clamp(0.0, 1.0);
    frame.hull_damage_ratio = (1.0 - ratio).clamp(0.0, 1.0);
    frame.critical_eject_warning = frame.hull <= frame.max_hull * critical_hull_ratio;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombatHitTarget {
    Dummy(usize),
    FrameLimb { frame_id: u32, socket: LimbSocket },
    Infantry(usize),
}

struct CombatTrace {
    distance: f32,
    target: Option<CombatHitTarget>,
    scenery: Option<(ColliderHandle, Vec3)>,
}

fn raised_shield(frame: &FrameCombatSnapshot) -> bool {
    frame.shield_raised && frame.has_offhand_shield && !frame.limb(LimbSocket::LeftArm).severed
}

struct SeverSocketParams {
    frame_id: u32,
    frame_kind: FrameModelKind,
    frame_pos: Vec3,
    tilt_rot: Quat,
    socket: LimbSocket,
    origin_kind: FrameModelKind,
    salvageable_arm: Option<ArmSide>,
    remaining_armor: f32,
    max_armor: f32,
    mounted_weapon: Option<FrameWeaponKind>,
    mounted_shield: bool,
}

fn within_planar_and_vertical(a: Vec3, b: Vec3, max_planar: f32, max_dy: f32) -> Option<f32> {
    let dy = (b.y - a.y).abs();
    if dy > max_dy {
        return None;
    }
    let horiz = Vec3::new(b.x - a.x, 0.0, b.z - a.z).length();
    (horiz <= max_planar).then_some(horiz)
}
