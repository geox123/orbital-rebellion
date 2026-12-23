use glam::{Quat, Vec3};
use hecs::{Entity, World};
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};
use rapier3d::parry::query::DefaultQueryDispatcher;
use rapier3d::prelude::*;

use crate::{ColliderSpec, PilotTuning, SectorScene};

pub const FIXED_DT: f32 = 1.0 / 60.0;
const MAX_PITCH_RAD: f32 = 1.50; // ~86 degrees

#[derive(Clone, Copy, Debug, Default)]
pub struct PilotInput {
    pub move_forward: f32,
    pub move_right: f32,
    pub sprint: bool,
    pub jump: bool,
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
    pub grounded: bool,
    pub sprinting: bool,
    pub tick: u64,
}

struct PilotComponent {
    feet_pos: Vec3,
    velocity: Vec3,
    yaw: f32,
    pitch: f32,
    grounded: bool,
    sprinting: bool,
}

pub struct HeadlessSimulation {
    ecs: World,
    pilot_entity: Entity,
    physics: PhysicsWorld,
    static_colliders: Vec<ColliderHandle>,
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
            grounded: false,
            sprinting: false,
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
            snap_to_ground: Some(CharacterLength::Absolute(0.25)),
            ..KinematicCharacterController::default()
        };

        let mut sim = Self {
            ecs,
            pilot_entity,
            physics,
            static_colliders: Vec::new(),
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
        let mut pilot = self
            .ecs
            .get::<&mut PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
        pilot.feet_pos = self.spawn_pos;
        pilot.velocity = Vec3::ZERO;
        pilot.yaw = self.spawn_yaw;
        pilot.pitch = 0.0;
        pilot.grounded = false;
        pilot.sprinting = false;
    }

    pub fn step(&mut self, input: PilotInput, dt: f32) {
        let dt = dt.max(1e-5);
        let tuning = self.tuning.clone();
        let (mut feet_pos, mut velocity, mut yaw, mut pitch, was_grounded) = {
            let pilot = self
                .ecs
                .get::<&PilotComponent>(self.pilot_entity)
                .expect("pilot entity exists");
            (
                pilot.feet_pos,
                pilot.velocity,
                pilot.yaw,
                pilot.pitch,
                pilot.grounded,
            )
        };

        // First-person look: positive mouse X turns right (decreases CCW yaw around +Y).
        yaw -= input.look_delta_x * tuning.mouse_sensitivity;
        pitch = (pitch - input.look_delta_y * tuning.mouse_sensitivity)
            .clamp(-MAX_PITCH_RAD, MAX_PITCH_RAD);

        // Compute horizontal wish direction relative to Pilot yaw (yaw = 0 faces -Z).
        let (sin_y, cos_y) = yaw.sin_cos();
        let forward = Vec3::new(-sin_y, 0.0, -cos_y);
        let right = Vec3::new(cos_y, 0.0, -sin_y);
        let mut wish = forward * input.move_forward + right * input.move_right;
        let has_move = wish.length_squared() > 1e-6;
        if has_move {
            wish = wish.normalize();
        }
        let sprinting = input.sprint && input.move_forward > 0.1;
        let speed = if sprinting {
            tuning.sprint_speed
        } else {
            tuning.walk_speed
        };
        velocity.x = wish.x * speed;
        velocity.z = wish.z * speed;

        if was_grounded && input.jump {
            velocity.y = tuning.jump_velocity;
        } else {
            velocity.y -= tuning.gravity * dt;
        }

        let desired = Vector::new(velocity.x * dt, velocity.y * dt, velocity.z * dt);
        let half_center_offset = tuning.capsule_half_height + tuning.capsule_radius;
        let capsule_center = feet_pos + Vec3::Y * half_center_offset;
        let capsule = Capsule::new_y(tuning.capsule_half_height, tuning.capsule_radius);
        let start_pose = Pose::from_translation(Vector::new(
            capsule_center.x,
            capsule_center.y,
            capsule_center.z,
        ));

        let dispatcher = DefaultQueryDispatcher;
        let queries = self.physics.broad_phase.as_query_pipeline(
            &dispatcher,
            &self.physics.bodies,
            &self.physics.colliders,
            QueryFilter::only_fixed(),
        );

        let moved = self
            .controller
            .move_shape(dt, &queries, &capsule, &start_pose, desired, |_| {});

        let applied = Vec3::new(moved.translation.x, moved.translation.y, moved.translation.z);
        feet_pos += applied;
        let grounded = moved.grounded;

        if grounded && velocity.y < 0.0 {
            velocity.y = 0.0;
        } else if velocity.y > 0.0 && applied.y < desired.y * 0.25 {
            // Ceiling bump stops upward velocity.
            velocity.y = 0.0;
        }

        let mut pilot = self
            .ecs
            .get::<&mut PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
        pilot.feet_pos = feet_pos;
        pilot.velocity = velocity;
        pilot.yaw = yaw;
        pilot.pitch = pitch;
        pilot.grounded = grounded;
        pilot.sprinting = sprinting && has_move;

        self.tick += 1;
    }

    pub fn snapshot(&self) -> PilotSnapshot {
        let pilot = self
            .ecs
            .get::<&PilotComponent>(self.pilot_entity)
            .expect("pilot entity exists");
        PilotSnapshot {
            position: pilot.feet_pos,
            eye_position: pilot.feet_pos + Vec3::Y * self.tuning.eye_height,
            velocity: pilot.velocity,
            yaw: pilot.yaw,
            pitch: pilot.pitch,
            grounded: pilot.grounded,
            sprinting: pilot.sprinting,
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
