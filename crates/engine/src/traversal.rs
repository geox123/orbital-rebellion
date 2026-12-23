use glam::Vec3;
use rapier3d::prelude::*;

use crate::{GrappleAnchor, GrappleAnchorKind, PilotTuning};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TraversalState {
    Grounded,
    Airborne,
    Sliding,
    WallRunning {
        wall_normal: Vec3,
    },
    Mantling,
    Grappling {
        target: Vec3,
        kind: GrappleAnchorKind,
    },
}

pub fn sample_ground_normal(queries: &QueryPipeline<'_>, feet_pos: Vec3, radius: f32) -> Option<Vec3> {
    let origin = Vector::new(feet_pos.x, feet_pos.y + radius + 0.15, feet_pos.z);
    let ray = Ray::new(origin, Vector::new(0.0, -1.0, 0.0));
    let (_handle, hit) = queries.cast_ray_and_get_normal(&ray, radius + 0.65, true)?;
    let n = Vec3::new(hit.normal.x, hit.normal.y, hit.normal.z).normalize_or(Vec3::Y);
    (n.y > 0.35).then_some(n)
}

pub fn has_headroom_to_stand(
    queries: &QueryPipeline<'_>,
    feet_pos: Vec3,
    tuning: &PilotTuning,
) -> bool {
    let stand_top = feet_pos.y + tuning.capsule_half_height * 2.0 + tuning.capsule_radius * 2.0;
    let slide_center_y = feet_pos.y + tuning.slide_capsule_half_height + tuning.capsule_radius;
    let cast_dist = (stand_top - slide_center_y - tuning.capsule_radius).max(0.05);
    let probe = Ball::new((tuning.capsule_radius * 0.85).max(0.1));
    let start = Pose::from_translation(Vector::new(feet_pos.x, slide_center_y, feet_pos.z));
    let hit = queries.cast_shape(
        &start,
        Vector::new(0.0, 1.0, 0.0),
        &probe,
        rapier3d::parry::query::details::ShapeCastOptions::with_max_time_of_impact(cast_dist),
    );
    hit.is_none()
}

/// Advances horizontal slide velocity using slope gravity acceleration and flat friction.
/// Returns `true` if the Pilot should continue sliding.
pub fn step_slide_velocity(
    velocity: &mut Vec3,
    ground_normal: Option<Vec3>,
    wish_dir: Vec3,
    crouch_held: bool,
    tuning: &PilotTuning,
    dt: f32,
) -> bool {
    let horiz = Vec3::new(velocity.x, 0.0, velocity.z);
    let speed = horiz.length();
    if speed < 1e-4 {
        return false;
    }
    let dir = horiz / speed;

    // Slight steering while sliding keeps control responsive without killing momentum.
    let steer_dir = if wish_dir.length_squared() > 1e-4 {
        (dir + wish_dir * 0.35 * dt).normalize_or(dir)
    } else {
        dir
    };

    let mut new_vel = steer_dir * speed;

    let mut on_downhill = false;
    if let Some(n) = ground_normal {
        let g = Vec3::new(0.0, -tuning.gravity, 0.0);
        let slope_accel = g - n * g.dot(n);
        let slope_horiz = Vec3::new(slope_accel.x, 0.0, slope_accel.z);
        if slope_horiz.length_squared() > 0.25 && slope_horiz.dot(steer_dir) > 0.0 {
            new_vel += slope_accel * dt * 1.15;
            on_downhill = true;
        }
    }

    let friction = if on_downhill {
        tuning.slide_friction * 0.25
    } else {
        tuning.slide_friction
    };
    let cur_horiz = Vec3::new(new_vel.x, 0.0, new_vel.z);
    let cur_speed = cur_horiz.length();
    let damped = (cur_speed - friction * dt).max(0.0);
    if cur_speed > 1e-4 {
        let scaled = cur_horiz * (damped / cur_speed);
        velocity.x = scaled.x;
        velocity.z = scaled.z;
    }
    // Keep vertical velocity modest on slopes; KCC snap_to_ground keeps feet hugging the surface.
    if on_downhill {
        velocity.y = new_vel.y.min(0.0);
    }

    crouch_held && damped >= tuning.slide_min_speed
}

/// Probes left, right, and angled-forward directions with a sphere cast to find a runnable vertical wall.
pub fn probe_wall_run(
    queries: &QueryPipeline<'_>,
    feet_pos: Vec3,
    yaw: f32,
    tuning: &PilotTuning,
    last_kicked_wall: Option<Vec3>,
) -> Option<Vec3> {
    let (sin_y, cos_y) = yaw.sin_cos();
    let forward = Vec3::new(-sin_y, 0.0, -cos_y);
    let right = Vec3::new(cos_y, 0.0, -sin_y);
    let chest = feet_pos + Vec3::Y * (tuning.capsule_half_height + tuning.capsule_radius * 0.5);
    let ball = Ball::new(0.22);
    let max_dist = tuning.capsule_radius + 0.45;
    let probe_dirs = [
        -right,
        right,
        (-right + forward * 0.5).normalize(),
        (right + forward * 0.5).normalize(),
    ];

    let mut best: Option<(f32, Vec3)> = None;
    for dir in probe_dirs {
        let start = Pose::from_translation(Vector::new(chest.x, chest.y, chest.z));
        let vel = Vector::new(dir.x, 0.0, dir.z);
        let opts = rapier3d::parry::query::details::ShapeCastOptions::with_max_time_of_impact(
            max_dist,
        );
        if let Some((_handle, hit)) = queries.cast_shape(&start, vel, &ball, opts) {
            let n = Vec3::new(hit.normal1.x, hit.normal1.y, hit.normal1.z).normalize_or(Vec3::ZERO);
            if n.y.abs() >= 0.25 || n.length_squared() < 0.5 {
                continue;
            }
            let horiz_n = Vec3::new(n.x, 0.0, n.z).normalize_or(Vec3::ZERO);
            if let Some(prev) = last_kicked_wall
                && horiz_n.dot(prev) > 0.75
            {
                continue;
            }
            if best.is_none_or(|(d, _)| hit.time_of_impact < d) {
                best = Some((hit.time_of_impact, horiz_n));
            }
        }
    }
    best.map(|(_, n)| n)
}

/// Projects the Pilot's forward/motion direction onto the horizontal tangent of the wall plane.
pub fn wall_run_tangent(wall_normal: Vec3, prefer_dir: Vec3) -> Vec3 {
    let tangent = Vec3::new(-wall_normal.z, 0.0, wall_normal.x).normalize_or(Vec3::NEG_Z);
    if tangent.dot(prefer_dir) >= 0.0 {
        tangent
    } else {
        -tangent
    }
}

pub fn wall_kick_velocity(
    wall_normal: Vec3,
    forward_dir: Vec3,
    tuning: &PilotTuning,
) -> Vec3 {
    let tangent = wall_run_tangent(wall_normal, forward_dir);
    wall_normal * tuning.wall_kick_normal_speed
        + tangent * tuning.wall_kick_forward_speed
        + Vec3::Y * tuning.wall_kick_up_speed
}

#[derive(Clone, Copy, Debug)]
pub struct MantleMotion {
    pub start: Vec3,
    pub target: Vec3,
    pub elapsed: f32,
    pub duration: f32,
}

impl MantleMotion {
    pub fn sample(&self) -> Vec3 {
        let t = (self.elapsed / self.duration.max(1e-4)).clamp(0.0, 1.0);
        // Vertical climbs fast early (sqrt) while horizontal tucks forward late (t^2) to clear lips cleanly.
        let t_vert = t.sqrt();
        let t_horiz = t * t;
        Vec3::new(
            self.start.x + (self.target.x - self.start.x) * t_horiz,
            self.start.y + (self.target.y - self.start.y) * t_vert,
            self.start.z + (self.target.z - self.start.z) * t_horiz,
        )
    }

    pub fn is_done(&self) -> bool {
        self.elapsed >= self.duration
    }
}

/// Dual forward/downward ledge probe checking chest obstacle height, top surface, and standing clearance.
pub fn probe_ledge_mantle(
    queries: &QueryPipeline<'_>,
    feet_pos: Vec3,
    forward: Vec3,
    horiz_vel: Vec3,
    tuning: &PilotTuning,
) -> Option<MantleMotion> {
    let forward = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::NEG_Z);
    let travel_dir = if horiz_vel.length_squared() > 1.0 {
        Vec3::new(horiz_vel.x, 0.0, horiz_vel.z).normalize_or(forward)
    } else {
        forward
    };
    let reach = tuning.capsule_radius + tuning.mantle_reach;
    let ball_radius = 0.18;
    let probe_ball = Ball::new(ball_radius);

    // Triple chest/head/upper sweep catches both solid waist-high walls and thin overhanging balcony slabs.
    let probe_heights = [
        feet_pos.y + 0.90,
        feet_pos.y + (tuning.capsule_half_height * 2.0 + tuning.capsule_radius * 1.4),
        feet_pos.y + tuning.mantle_max_height - 0.12,
    ];
    let mut wall_hit = None;
    for h in probe_heights {
        let fwd_start = Pose::from_translation(Vector::new(feet_pos.x, h, feet_pos.z));
        let fwd_vel = Vector::new(forward.x, 0.0, forward.z);
        if let Some((_h, hit)) = queries.cast_shape(
            &fwd_start,
            fwd_vel,
            &probe_ball,
            rapier3d::parry::query::details::ShapeCastOptions::with_max_time_of_impact(reach),
        ) {
            let n = Vec3::new(hit.normal1.x, hit.normal1.y, hit.normal1.z);
            let horiz_n = Vec3::new(n.x, 0.0, n.z).normalize_or(Vec3::ZERO);
            if n.y.abs() <= 0.5 && forward.dot(-horiz_n) > 0.45 && travel_dir.dot(-horiz_n) > 0.55 {
                wall_hit = Some(hit);
                break;
            }
        }
    }
    let hit_wall = wall_hit?;

    // Cast straight down from just past the ledge face to discover the walkable top surface.
    let wall_face_dist = hit_wall.time_of_impact + ball_radius;
    let step_past = (wall_face_dist + 0.25).min(reach + 0.35);
    let sample_xz = feet_pos + forward * step_past;
    let top_ray_y = feet_pos.y + tuning.mantle_max_height + 0.35;
    let down_ray = Ray::new(
        Vector::new(sample_xz.x, top_ray_y, sample_xz.z),
        Vector::new(0.0, -1.0, 0.0),
    );
    let max_drop = tuning.mantle_max_height;
    let (_handle, top_hit) = queries.cast_ray_and_get_normal(&down_ray, max_drop, true)?;
    let top_normal = Vec3::new(top_hit.normal.x, top_hit.normal.y, top_hit.normal.z);
    if top_normal.y < 0.7 {
        return None;
    }
    let ledge_y = top_ray_y - top_hit.time_of_impact;
    let height_delta = ledge_y - feet_pos.y;
    if height_delta < 0.42 || height_delta > tuning.mantle_max_height {
        return None;
    }

    let target = Vec3::new(sample_xz.x, ledge_y + 0.02, sample_xz.z);

    // Ensure standing capsule fits at the destination without intersecting a ceiling or railing.
    let stand_capsule = Capsule::new_y(tuning.capsule_half_height, tuning.capsule_radius * 0.9);
    let target_center = target + Vec3::Y * (tuning.capsule_half_height + tuning.capsule_radius);
    let check_start = Pose::from_translation(Vector::new(
        target_center.x,
        target_center.y,
        target_center.z,
    ));
    let blocked = queries.cast_shape(
        &check_start,
        Vector::new(0.0, 0.01, 0.0),
        &stand_capsule,
        rapier3d::parry::query::details::ShapeCastOptions::with_max_time_of_impact(0.02),
    );
    if blocked.is_some() {
        return None;
    }

    Some(MantleMotion {
        start: feet_pos,
        target,
        elapsed: 0.0,
        duration: tuning.mantle_duration,
    })
}

pub fn look_direction(yaw: f32, pitch: f32) -> Vec3 {
    let (sin_y, cos_y) = yaw.sin_cos();
    let (sin_p, cos_p) = pitch.sin_cos();
    Vec3::new(-sin_y * cos_p, sin_p, -cos_y * cos_p).normalize_or(Vec3::NEG_Z)
}

/// Finds the best unobstructed grapple anchor inside the Pilot's aim cone and range.
pub fn find_best_grapple_anchor(
    queries: &QueryPipeline<'_>,
    anchors: &[GrappleAnchor],
    eye: Vec3,
    look_dir: Vec3,
    tuning: &PilotTuning,
) -> Option<GrappleAnchor> {
    let look_dir = look_dir.normalize_or(Vec3::NEG_Z);
    let mut best: Option<(f32, &GrappleAnchor)> = None;
    for anchor in anchors {
        let to_anchor = anchor.position - eye;
        let dist = to_anchor.length();
        if dist < tuning.grapple_arrival_distance || dist > tuning.grapple_max_range {
            continue;
        }
        let dir = to_anchor / dist;
        let align = dir.dot(look_dir);
        if align < tuning.grapple_cone_cos {
            continue;
        }
        // Leave a 0.65m endpoint margin so the anchor's own ledge/chimney lip doesn't self-block LOS.
        let ray_len = (dist - 0.65).max(0.1);
        let ray = Ray::new(
            Vector::new(eye.x, eye.y, eye.z),
            Vector::new(dir.x, dir.y, dir.z),
        );
        if queries.cast_ray(&ray, ray_len, true).is_some() {
            continue;
        }
        if best.is_none_or(|(best_align, _)| align > best_align) {
            best = Some((align, anchor));
        }
    }
    best.map(|(_, a)| a.clone())
}
