use glam::{Quat, Vec3};
use hecs::{Entity, World};
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
use rapier3d::parry::query::DefaultQueryDispatcher;
use rapier3d::prelude::*;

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
}

pub struct HeadlessSimulation {
    ecs: World,
    pilot_entity: Entity,
    physics: PhysicsWorld,
    static_colliders: Vec<ColliderHandle>,
    grapple_anchors: Vec<GrappleAnchor>,
    controller: KinematicCharacterController,
    tuning: PilotTuning,
    spawn_pos: Vec3,
    spawn_yaw: f32,
    tick: u64,
}

impl HeadlessSimulation {
    pub fn new(scene: &SectorScene, tuning: PilotTuning) -> Self {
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
            controller,
            tuning,
            spawn_pos: scene.pilot_spawn,
            spawn_yaw: scene.pilot_spawn_yaw,
            tick: 0,
        };
        sim.rebuild_scene_colliders(scene);
        sim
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
            tick: self.tick,
        }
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
