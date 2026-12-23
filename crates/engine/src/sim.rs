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
    weapons: WeaponCatalog,
    controller: KinematicCharacterController,
    tuning: PilotTuning,
    spawn_pos: Vec3,
    spawn_yaw: f32,
    tick: u64,
}

impl HeadlessSimulation {
    pub fn new(scene: &SectorScene, tuning: PilotTuning) -> Self {
        Self::with_weapons(scene, tuning, WeaponCatalog::default())
    }

    pub fn with_weapons(scene: &SectorScene, tuning: PilotTuning, weapons: WeaponCatalog) -> Self {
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
            weapons,
            controller,
            tuning,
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
        self.set_pilot_pose(self.spawn_pos, self.spawn_yaw, 0.0);
    }

    /// Places the Pilot at an explicit feet position and orientation, clearing velocity and active traversal.
    pub fn set_pilot_pose(&mut self, feet_pos: Vec3, yaw: f32, pitch: f32) {
        let mut pilot = self
            .ecs
            .get::<&mut PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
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

        // Compute horizontal wish direction relative to Pilot yaw (yaw = 0 faces -Z).
        let (sin_y, cos_y) = pilot.yaw.sin_cos();
        let forward = Vec3::new(-sin_y, 0.0, -cos_y);
        let right = Vec3::new(cos_y, 0.0, -sin_y);
        let mut wish = forward * input.move_forward + right * input.move_right;
        let has_move = wish.length_squared() > 1e-6;
        if has_move {
            wish = wish.normalize();
        }
        let sprinting = input.sprint && input.move_forward > 0.1;

        self.step_weapon(&mut pilot, input, dt);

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
            tick: self.tick,
        }
    }

    fn step_weapon(&mut self, pilot: &mut PilotComponent, input: PilotInput, dt: f32) {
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

            let ray = Ray::new(
                Vector::new(eye.x, eye.y, eye.z),
                Vector::new(dir.x, dir.y, dir.z),
            );
            let dispatcher = DefaultQueryDispatcher;
            let queries = self.query_pipeline(&dispatcher);
            let world_dist = queries
                .cast_ray(&ray, spec.max_range, true)
                .map(|(_, toi)| toi)
                .unwrap_or(spec.max_range);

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
                if let Some(toi) = ray_aabb_toi(eye, dir, min, max, world_dist)
                    && closest_dummy.is_none_or(|(_, best)| toi < best)
                {
                    closest_dummy = Some((idx, toi));
                }
            }

            let (dist, hit_target) = if let Some((idx, toi)) = closest_dummy {
                let dummy = &mut self.dummies[idx];
                dummy.health = (dummy.health - spec.damage).max(0.0);
                dummy.hit_flash = 0.14;
                self.events.push(CombatEvent::DummyDamaged {
                    dummy_id: dummy.id,
                    damage: spec.damage,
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
                (toi, true)
            } else {
                (world_dist, false)
            };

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
            let collider = match &sc.spec {
                ColliderSpec::Cuboid {
                    center,
                    rotation,
                    half_extents,
                } => {
                    let q = normalize_quat(*rotation);
                    ColliderBuilder::cuboid(half_extents.x, half_extents.y, half_extents.z)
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
                        Some(builder) => builder.build(),
                        None => continue,
                    }
                }
                ColliderSpec::Trimesh { vertices, indices } => {
                    let pts: Vec<Vector> =
                        vertices.iter().map(|v| Vector::new(v.x, v.y, v.z)).collect();
                    match ColliderBuilder::trimesh(pts, indices.clone()) {
                        Ok(builder) => builder.build(),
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
