//! Condensation and hot metal after a Frame shot. Keep the initial posed
//! muzzle in world space as the firing arm recoils, independent of the beam.
use super::{DynamicMeshes, TracerSnapshot};
use crate::atmosphere::quad;
use glam::{Vec3, vec3};

#[derive(Clone, Copy)]
pub(super) struct Wake {
    ray: (Vec3, Vec3),
    start: Vec3,
    direction: Vec3,
    age: f32,
    hit: bool,
}

const LIFETIME: f32 = 0.64;

pub(super) fn emit(out: &mut DynamicMeshes, tracer: &TracerSnapshot, posed: &TracerSnapshot) {
    let ray = (tracer.start, tracer.end);
    // The same tracer is presented on many consecutive frames. The
    // original ray stays fixed even if the animated start point changes.
    if out
        .wakes
        .iter()
        .any(|w| w.ray == ray && (w.age - tracer.age).abs() < 0.052)
    {
        return;
    }
    let wake = Wake {
        ray,
        start: posed.start,
        direction: (posed.end - posed.start).normalize_or(Vec3::NEG_Z),
        age: tracer.age,
        hit: posed.hit_target,
    };
    wake.draw(out);
    out.wakes.push(wake);
}

pub(super) fn advance(out: &mut DynamicMeshes) {
    if !out.storm_detail {
        out.wakes.clear();
        return;
    }
    out.wakes.retain_mut(|w| {
        w.age += out.delta;
        w.age < LIFETIME
    });
    for index in 0..out.wakes.len() {
        out.wakes[index].draw(out);
    }
}

impl Wake {
    fn draw(self, out: &mut DynamicMeshes) {
        let t = self.age;
        let ray = self.direction;
        let seed = self.start.dot(vec3(8.7, 3.45, 1.9));
        let side = ray.any_orthonormal_vector();
        let up = ray.cross(side);
        let wind = vec3(1.25, 0.67, 0.43);
        let eye = (out.eye - self.start).normalize_or(Vec3::Z);
        let right = Vec3::Y.cross(eye).normalize_or(Vec3::X);
        let vertical = eye.cross(right);
        // Five lobes burst forward then roll out into the crosswind.
        let fade = (1. - t / LIFETIME).powi(2) * (t * 38.).min(1.);
        let thrust = 1. - (-8. * t).exp();
        for i in 0..5 {
            let a = seed + i as f32 * 2.39996;
            let radial = side * a.sin() + up * a.cos();
            let center = self.start
                + ray * (0.32 + thrust * (1.3 + 0.76 * (3.4 * a).cos()))
                + radial * (0.13 + 0.41 * thrust)
                + wind * t;
            let radius = 0.21 + 0.43 * thrust + t * 0.48;
            quad(
                out,
                center,
                right * radius,
                vertical * (radius * 0.81),
                [0.59, 0.66, 0.71, fade * 0.30],
                40,
            );
        }
        if !self.hit || t > 0.47 {
            return;
        }
        // Cool short-lived fragments in a cone pointing back from armor.
        // Occlusion and the reflected view both use the same streak geometry.
        let tip = self.ray.1;
        let face = (out.eye - tip).normalize_or(-ray);
        for i in 0..32 {
            let a = seed + i as f32 * 2.39996;
            let life = 0.24 + 0.17 * (a * 5.43).sin();
            if t >= life {
                continue;
            }
            let phase = t / life;
            let axis = side * a.sin() + up * a.cos();
            let velocity =
                axis * (6. + 4.2 * (a * 7.21).cos()) - ray * (3.1 + 2.7 * (a * 4.31).sin());
            let speed = (-3.1 * t).exp();
            let center =
                tip - ray * 0.10 + velocity * ((1. - speed) / 3.1) - Vec3::Y * (4.905 * t * t);
            if center.y < 0.025 {
                continue;
            }
            let motion = (velocity * speed - Vec3::Y * (9.81 * t)) * 0.013;
            let edge = face.cross(motion).normalize_or(side) * (0.018 + 0.016 * (1. - phase));
            let heat = 1. - phase;
            quad(
                out,
                center,
                motion,
                edge,
                [
                    1.4 + 6.9 * heat,
                    0.23 + 4.19 * heat * heat,
                    1.23 * heat.powi(4),
                    heat,
                ],
                20,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbital_rebellion_engine::WeaponKind;
    #[test]
    fn vapor_detaches_from_the_recoiling_barrel_and_fades_on_schedule() {
        let mut out = DynamicMeshes {
            storm_detail: true,
            delta: 0.016,
            ..Default::default()
        };
        let mut tracer = TracerSnapshot {
            start: Vec3::Y,
            end: Vec3::Y - Vec3::Z * 19.,
            age: 0.015,
            lifetime: 0.14,
            hit_target: true,
            weapon: WeaponKind::PilotRailMusket,
        };
        emit(&mut out, &tracer, &tracer);
        let first = tracer.start;
        for _ in 0..6 {
            out.clear();
            advance(&mut out);
            tracer.age += out.delta;
            let mut posed = tracer;
            posed.start += Vec3::X;
            emit(&mut out, &tracer, &posed);
            assert_eq!(out.wakes.len(), 1);
            assert_eq!(out.wakes[0].start, first);
            assert!(!out.particle_indices.is_empty());
        }
        out.delta = LIFETIME;
        out.clear();
        advance(&mut out);
        assert!(out.wakes.is_empty() && out.particle_indices.is_empty());
    }
}
