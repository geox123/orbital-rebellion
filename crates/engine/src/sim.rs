use glam::{Quat, Vec3};
use hecs::{Entity, World};
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
use rapier3d::parry::query::DefaultQueryDispatcher;
use rapier3d::prelude::*;

use crate::combat::{
    CombatEvent, DUMMY_HALF_EXTENTS, DroppedWeaponSnapshot, DummySnapshot, PICKUP_INTERACT_RANGE,
    TRACER_LIFETIME_SEC, TracerSnapshot, WeaponCatalog, WeaponKind, WeaponSpec, WeaponState,
    ray_aabb_toi,
};
use crate::frame::{
    CameraMode, ChassisPowerState, FrameCameraSnapshot, FrameEvent, FrameSnapshot, FrameTuning,
    LanternCoreId,
};
use crate::traversal::{
    MantleMotion, TraversalState, find_best_grapple_anchor, has_headroom_to_stand, look_direction,
    probe_ledge_mantle, probe_wall_run, sample_ground_normal, step_slide_velocity,
    wall_kick_velocity, wall_run_tangent,
};
use crate::{ColliderSpec, GrappleAnchor, PilotTuning, SectorScene};

pub const FIXED_DT: f32 = 1.0 / 60.0;
const MAX_PITCH_RAD: f32 = 1.50; // ~86 degrees
const AIR_ACCEL: f32 = 10.0;
const SLIDE_COOLDOWN_SEC: f32 = 0.35;
const WALL_RUN_MIN_CLEARANCE: f32 = 0.20;
const GRAPPLE_MAX_DURATION_SEC: f32 = 2.2;
const GROUP_ENVIRONMENT: Group = Group::GROUP_1;

#[derive(Clone, Copy, Debug, Default)]
pub struct PilotInput {
    pub move_forward: f32,
    pub move_right: f32,
    pub sprint: bool,
    pub jump: bool,
    pub crouch: bool,
    pub grapple: bool,
    pub fire: bool,
    pub reload: bool,
    pub interact: bool,
    pub eject: bool,
    pub toggle_camera: bool,
    pub extract_core: bool,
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
    active_frame_id: Option<u32>,
    carried_core: Option<LanternCoreId>,
    camera_mode: CameraMode,
}

pub struct HeadlessSimulation {
    ecs: World,
    pilot_entity: Entity,
    physics: PhysicsWorld,
    static_colliders: Vec<ColliderHandle>,
    grapple_anchors: Vec<GrappleAnchor>,
    dummies: Vec<DummySnapshot>,
    dropped_weapons: Vec<DroppedWeaponSnapshot>,
    tracers: Vec<TracerSnapshot>,
    events: Vec<CombatEvent>,
    frames: Vec<FrameSnapshot>,
    frame_events: Vec<FrameEvent>,
    weapons: WeaponCatalog,
    controller: KinematicCharacterController,
    frame_controller: KinematicCharacterController,
    tuning: PilotTuning,
    frame_tuning: FrameTuning,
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
                max_height: CharacterLength::Absolute(0.65),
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
            grapple_anchors: scene.grapple_anchors.clone(),
            dummies: Vec::new(),
            dropped_weapons: Vec::new(),
            tracers: Vec::new(),
            events: Vec::new(),
            frames: Vec::new(),
            frame_events: Vec::new(),
            weapons,
            controller,
            frame_controller,
            tuning,
            frame_tuning,
            spawn_pos: scene.pilot_spawn,
            spawn_yaw: scene.pilot_spawn_yaw,
            tick: 0,
        };
        sim.rebuild_scene_colliders(scene);
        sim.spawn_scene_entities(scene);
        sim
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
        let new_max = tuning.max_hull.max(1.0);
        for frame in &mut self.frames {
            let ratio = (frame.hull / frame.max_hull.max(1.0)).clamp(0.0, 1.0);
            frame.max_hull = new_max;
            frame.hull = new_max * ratio;
            sync_frame_hull_ratios(frame, tuning.critical_hull_ratio);
        }
        self.frame_tuning = tuning;
    }

    pub fn frames(&self) -> Vec<FrameSnapshot> {
        self.frames.clone()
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

    pub fn set_pilot_has_core(&mut self, core: Option<LanternCoreId>) {
        let mut pilot = self
            .ecs
            .get::<&mut PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
        pilot.carried_core = core;
    }

    pub fn set_frame_pose(&mut self, frame_id: u32, pos: Vec3, yaw: f32) {
        if let Some(frame) = self.frames.iter_mut().find(|f| f.id == frame_id) {
            frame.position = pos;
            frame.velocity = Vec3::ZERO;
            frame.yaw = yaw;
            frame.dash_remaining = 0.0;
        }
    }

    pub fn damage_frame(&mut self, frame_id: u32, damage: f32) {
        let crit_ratio = self.frame_tuning.critical_hull_ratio;
        let Some(frame) = self.frames.iter_mut().find(|f| f.id == frame_id) else {
            return;
        };
        let damage = damage.max(0.0);
        frame.hull = (frame.hull - damage).max(0.0);
        sync_frame_hull_ratios(frame, crit_ratio);
        self.frame_events.push(FrameEvent::HullDamaged {
            frame_id,
            damage,
            remaining_hull: frame.hull,
            critical: frame.critical_eject_warning,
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
        self.compute_frame_camera_at(frame.position, yaw, pitch, mode)
    }

    /// Computes the Frame camera using an explicit (e.g., render-interpolated) Frame base position.
    pub fn compute_frame_camera_at(
        &self,
        frame_pos: Vec3,
        yaw: f32,
        pitch: f32,
        mode: CameraMode,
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

        let (hit_dist, _) = self.raycast_world_and_dummies(position, look_dir, 200.0);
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
        self.frames = scene
            .frame_spawns
            .iter()
            .enumerate()
            .map(|(i, f)| FrameSnapshot {
                id: i as u32 + 1,
                kind: f.kind,
                position: f.position,
                velocity: Vec3::ZERO,
                yaw: f.yaw,
                grounded: true,
                power: ChassisPowerState::Inert,
                hull: self.frame_tuning.max_hull,
                max_hull: self.frame_tuning.max_hull,
                hull_damage_ratio: 0.0,
                critical_eject_warning: false,
                dash_cooldown: 0.0,
                dash_remaining: 0.0,
                hop_cooldown: 0.0,
                occupied_by_pilot: false,
            })
            .collect();
        self.tracers.clear();
    }

    pub fn tuning(&self) -> &PilotTuning {
        &self.tuning
    }

    /// Applies updated Pilot tuning values in-place without resetting world state or pose.
    pub fn update_tuning(&mut self, tuning: PilotTuning) {
        self.physics.gravity = Vector::new(0.0, -tuning.gravity, 0.0);
        self.tuning = tuning;
    }

    /// Replaces courtyard collision geometry while preserving the Pilot's current pose and view.
    /// Updates the active spawn point when the scene defines one, and rescues the Pilot if below the floor.
    pub fn reload_scene(&mut self, scene: &SectorScene) {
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
    pub fn set_pilot_pose(&mut self, feet_pos: Vec3, yaw: f32, pitch: f32) {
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
            self.step_active_frame(&mut pilot, frame_id, input, wish, has_move, forward, dt);
            *self
                .ecs
                .get::<&mut PilotComponent>(self.pilot_entity)
                .expect("pilot entity exists") = pilot;
            self.tick += 1;
            return;
        }

        // Let unoccupied airborne Frames settle cleanly onto the courtyard floor.
        self.step_unoccupied_frames(dt);

        // Handle Lantern Core extraction or Frame embark before weapon pickup if closer/no pickup.
        if input.extract_core
            && pilot.carried_core.is_none()
            && let Some((frame_idx, _)) = self.nearby_frame_index(pilot.feet_pos)
            && let ChassisPowerState::Powered { core } = self.frames[frame_idx].power
        {
            let frame_id = self.frames[frame_idx].id;
            self.frames[frame_idx].power = ChassisPowerState::Inert;
            pilot.carried_core = Some(core);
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
                self.frame_events.push(FrameEvent::CoreSlotted {
                    frame_id: frame.id,
                    core,
                    kind: frame.kind,
                });
            }
            ChassisPowerState::Powered { .. } => {}
        }
        frame.occupied_by_pilot = true;
        pilot.active_frame_id = Some(frame.id);
        pilot.yaw = frame.yaw;
        pilot.velocity = Vec3::ZERO;
        pilot.traversal = TraversalState::Grounded;
        pilot.mantle = None;
        pilot.grapple_timer = 0.0;
        pilot.roll = 0.0;
        pilot.sprinting = false;
        pilot.feet_pos = frame.position + Vec3::Y * 3.8;
        self.frame_events.push(FrameEvent::PilotEmbarked {
            frame_id: frame.id,
            kind: frame.kind,
        });
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn step_active_frame(
        &mut self,
        pilot: &mut PilotComponent,
        frame_id: u32,
        input: PilotInput,
        wish: Vec3,
        has_move: bool,
        forward: Vec3,
        dt: f32,
    ) {
        self.step_fx_timers(dt);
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
            frame.dash_remaining = 0.0;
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
        frame.dash_cooldown = (frame.dash_cooldown - dt).max(0.0);
        frame.dash_remaining = (frame.dash_remaining - dt).max(0.0);
        frame.hop_cooldown = (frame.hop_cooldown - dt).max(0.0);
        frame.yaw = pilot.yaw;

        if input.sprint && frame.dash_cooldown <= 0.0 && frame.dash_remaining <= 0.0 {
            let dash_dir = if has_move { wish } else { forward };
            frame.velocity.x = dash_dir.x * ft.dash_speed;
            frame.velocity.z = dash_dir.z * ft.dash_speed;
            frame.dash_remaining = ft.dash_duration;
            frame.dash_cooldown = ft.dash_cooldown;
            self.frame_events
                .push(FrameEvent::BoostDashed { frame_id });
        } else if frame.dash_remaining > 0.0 {
            let horiz = Vec3::new(frame.velocity.x, 0.0, frame.velocity.z);
            let dir = if horiz.length_squared() > 1e-4 {
                horiz.normalize()
            } else {
                forward
            };
            frame.velocity.x = dir.x * ft.dash_speed;
            frame.velocity.z = dir.z * ft.dash_speed;
        } else {
            frame.velocity.x = wish.x * ft.walk_speed;
            frame.velocity.z = wish.z * ft.walk_speed;
        }

        let mut hopped_this_tick = false;
        if input.jump && frame.grounded && frame.hop_cooldown <= 0.0 {
            frame.velocity.y = ft.hop_velocity;
            frame.hop_cooldown = ft.hop_cooldown;
            frame.grounded = false;
            hopped_this_tick = true;
            self.frame_events
                .push(FrameEvent::ThrusterHopped { frame_id });
        } else {
            frame.velocity.y -= ft.gravity * dt;
        }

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
        let queries = self.query_pipeline(&dispatcher);
        let moved =
            self.frame_controller
                .move_shape(dt, &queries, &capsule, &start_pose, desired, |_| {});
        let applied = Vec3::new(moved.translation.x, moved.translation.y, moved.translation.z);
        frame.position += applied;
        frame.grounded = moved.grounded && !hopped_this_tick;
        if (frame.grounded && frame.velocity.y < 0.0)
            || (frame.velocity.y > 0.0 && applied.y < desired.y * 0.25)
        {
            frame.velocity.y = 0.0;
        }

        self.frames[frame_idx] = frame;
        pilot.feet_pos = frame.position + Vec3::Y * 3.8;
        pilot.velocity = frame.velocity;
        pilot.grounded = frame.grounded;
        pilot.roll = 0.0;
        pilot.sprinting = frame.dash_remaining > 0.0;

        if input.fire && !pilot.fire_held_last_tick && pilot.weapon.fire_cooldown <= 0.0 {
            let spec = self.weapons.spec(WeaponKind::PilotRailMusket).clone();
            pilot.weapon.fire_cooldown = spec.fire_interval;
            if let Some(cam) =
                self.compute_frame_camera(frame_id, pilot.yaw, pilot.pitch, pilot.camera_mode)
            {
                let (dist, hit_idx) = self.raycast_world_and_dummies(
                    cam.weapon_muzzle,
                    cam.weapon_aim_dir,
                    spec.max_range,
                );
                let hit_target = self.apply_dummy_hit(hit_idx, spec.damage);
                let end = cam.weapon_muzzle + cam.weapon_aim_dir * dist;
                self.tracers.push(TracerSnapshot {
                    start: cam.weapon_muzzle,
                    end,
                    age: 0.0,
                    lifetime: TRACER_LIFETIME_SEC,
                    hit_target,
                    weapon: WeaponKind::PilotRailMusket,
                });
                self.events.push(CombatEvent::WeaponFired {
                    weapon: WeaponKind::PilotRailMusket,
                    origin: cam.weapon_muzzle,
                    end,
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
            if frame.occupied_by_pilot || (frame.grounded && frame.velocity.y.abs() < 1e-3) {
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
        }
    }

    fn step_fx_timers(&mut self, dt: f32) {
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

    fn raycast_world_and_dummies(
        &self,
        origin: Vec3,
        dir: Vec3,
        max_range: f32,
    ) -> (f32, Option<usize>) {
        let ray = Ray::new(
            Vector::new(origin.x, origin.y, origin.z),
            Vector::new(dir.x, dir.y, dir.z),
        );
        let dispatcher = DefaultQueryDispatcher;
        let queries = self.query_pipeline(&dispatcher);
        let world_dist = queries
            .cast_ray(&ray, max_range, true)
            .map(|(_, toi)| toi)
            .unwrap_or(max_range);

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
        match closest_dummy {
            Some((idx, toi)) => (toi, Some(idx)),
            None => (world_dist, None),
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

            let (dist, hit_idx) = self.raycast_world_and_dummies(eye, dir, spec.max_range);
            let hit_target = self.apply_dummy_hit(hit_idx, spec.damage);

            let end = eye + dir * dist;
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
                end,
                hit_target,
            });
        }
        pilot.fire_held_last_tick = input.fire;
    }

    fn rebuild_scene_colliders(&mut self, scene: &SectorScene) {
        for handle in self.static_colliders.drain(..) {
            self.physics.colliders.remove(
                handle,
                &mut self.physics.islands,
                &mut self.physics.bodies,
                &mut self.physics.soft_bodies,
                true,
            );
        }

        for sc in &scene.colliders {
            let env_groups = InteractionGroups::new(
                GROUP_ENVIRONMENT,
                Group::ALL,
                InteractionTestMode::And,
            );
            let collider = match &sc.spec {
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
            let handle = self.physics.colliders.insert(collider);
            self.static_colliders.push(handle);
        }

        // Populate broad-phase BVH immediately for query_pipeline calls before stepping physics.
        self.physics.step();
    }
}

fn normalize_quat(q: Quat) -> Quat {
    if q.length_squared() > 1e-6 {
        q.normalize()
    } else {
        Quat::IDENTITY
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
