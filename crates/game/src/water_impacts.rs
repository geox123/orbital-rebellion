//! Short-lived, world-space disturbances. Ambient occlusion and camera mode
//! have no bearing on whether a boot or a piece of debris enters the water.
mod feet;

use std::collections::HashMap;

use glam::{Vec2, Vec3, Vec3Swizzles, vec2, vec3};
use orbital_rebellion_engine::{
    FIXED_DT, FrameCombatSnapshot, LimbSocket, SeveredLimbDebrisSnapshot,
};

use crate::{ActiveSector, atmosphere, combat_visuals::DynamicMeshes, motion::Stride};

const CAPACITY: usize = 12;
pub(crate) type Uniforms = [[f32; 4]; CAPACITY];

#[derive(Clone, Copy, Default, Debug)]
struct Impact {
    pos: Vec3,
    age: f32,
    strength: f32,
    puddle: bool,
}

impl Impact {
    fn energy(self) -> f32 {
        let lifetime = if self.puddle { 1.10 } else { 1.68 };
        self.strength * (1. - self.age / lifetime).max(0.)
    }
}

#[derive(Default, Clone, Copy)]
struct Impacts {
    slots: [Impact; CAPACITY],
    len: usize,
}

impl Impacts {
    fn advance(&mut self, dt: f32) {
        let mut n = 0;
        for i in 0..self.len {
            let mut hit = self.slots[i];
            hit.age += dt;
            if hit.energy() > 0. {
                self.slots[n] = hit;
                n += 1;
            }
        }
        self.len = n;
    }

    fn push(&mut self, hit: Impact) {
        if hit.age < 0. || hit.energy() <= 0. {
            return;
        }
        if self.len < CAPACITY {
            self.slots[self.len] = hit;
            self.len += 1;
        } else {
            let weakest = self
                .slots
                .iter_mut()
                .min_by(|a, b| a.energy().total_cmp(&b.energy()))
                .unwrap();
            if hit.energy() > weakest.energy() {
                *weakest = hit;
            }
        }
    }
}

fn surface(sector: ActiveSector, p: Vec3, time: f32) -> Option<(f32, bool)> {
    if sector == ActiveSector::Courtyard {
        return Some((0.04, true));
    }
    atmosphere::water_level(sector, p, time).map(|height| (height, false))
}

// Match basin() in surface.wgsl only at contact time. The shader further masks
// each ripple to the submerged portion of each stone using its relief texture.
fn basin(p: Vec2) -> f32 {
    fn hash(p: Vec2) -> f32 {
        let h = (vec3(p.x, p.y, p.x) * vec3(0.1031, 0.1030, 0.0973)).fract_gl();
        let h = h + h.dot(h.yzx() + Vec3::splat(33.33));
        ((h.x + h.y) * h.z).fract()
    }
    fn noise(p: Vec2) -> f32 {
        let i = p.floor();
        let f = p - i;
        let u = f * f * (3. - 2. * f);
        let lo = hash(i) * (1. - u.x) + hash(i + Vec2::X) * u.x;
        let hi = hash(i + Vec2::Y) * (1. - u.x) + hash(i + Vec2::ONE) * u.x;
        lo * (1. - u.y) + hi * u.y
    }
    0.70 * noise(p * 0.30) + 0.25 * noise(p * 1.51 + vec2(33., -9.)) + 0.05 * noise(p * 9.1)
}

#[derive(Default)]
pub(crate) struct WaterImpacts {
    feet: feet::Feet,
    limbs: HashMap<u32, Vec3>,
    last_tick: u64,
    active: Impacts,
    // The fracture simulation owns a timestamped history. Merge its live
    // entries for this draw only, never feed their ages back into active.
    visible: Impacts,
}

impl WaterImpacts {
    pub(crate) fn sample(
        &mut self,
        combats: &[FrameCombatSnapshot],
        strides: &HashMap<u32, Stride>,
        (tick, debris): (u64, &[SeveredLimbDebrisSnapshot]),
        sector: ActiveSector,
        time: f32,
        dt: f32,
    ) {
        self.active.advance(dt);
        self.feet
            .sample(combats, strides, sector, time, dt, |mut hit| {
                if hit.puddle {
                    hit.strength *= ((basin(hit.pos.xz()) - 0.38) * 4.).clamp(0., 1.);
                }
                self.active.push(hit);
            });
        // Detached limbs use the last fixed pose, unlike the interpolated boots.
        // Multiple draws of the same physics tick must not amplify a splash.
        if tick != self.last_tick {
            let elapsed = tick.saturating_sub(self.last_tick) as f32 * FIXED_DT;
            self.last_tick = tick;
            self.sample_debris(debris, sector, time, elapsed);
        }
        self.visible = self.active;
    }

    fn sample_debris(
        &mut self,
        debris: &[SeveredLimbDebrisSnapshot],
        sector: ActiveSector,
        time: f32,
        dt: f32,
    ) {
        for part in debris {
            // Project the same rotating box used by the simulation onto Y.
            let half = match part.socket {
                LimbSocket::Head => vec3(0.42, 0.48, 0.42),
                LimbSocket::LeftPauldron | LimbSocket::RightPauldron => vec3(0.45, 0.35, 0.50),
                LimbSocket::LeftArm | LimbSocket::RightArm => vec3(0.85, 0.38, 0.38),
                LimbSocket::Core => continue,
            };
            let bottom =
                part.position - Vec3::Y * (part.rotation.inverse() * Vec3::Y).abs().dot(half);
            if let Some(prev) = self.limbs.insert(part.id, bottom)
                && let Some(hit) = debris_entry(prev, bottom, sector, time, dt)
            {
                self.active.push(hit);
            }
        }
        if self.limbs.len() > debris.len() {
            self.limbs
                .retain(|id, _| debris.iter().any(|part| part.id == *id));
        }
    }

    pub(crate) fn plank(&mut self, pos: Vec3, age: f32) {
        // One burst per cluster of chips shed by the same course of timber.
        if self.visible.slots[..self.visible.len]
            .iter()
            .any(|other| (other.age - age).abs() < 0.12 && other.pos.distance_squared(pos) < 0.60)
        {
            return;
        }
        self.visible.push(Impact {
            pos,
            age,
            strength: 0.76,
            puddle: false,
        });
    }

    pub(crate) fn uniforms(&self) -> Uniforms {
        let mut data = Uniforms::default();
        for (slot, hit) in data.iter_mut().zip(&self.visible.slots[..self.visible.len]) {
            *slot = [
                hit.pos.x,
                hit.pos.z,
                hit.age,
                if hit.puddle {
                    -hit.strength
                } else {
                    hit.strength
                },
            ];
        }
        data
    }
}

fn debris_entry(
    prev: Vec3,
    bottom: Vec3,
    sector: ActiveSector,
    time: f32,
    dt: f32,
) -> Option<Impact> {
    if dt <= 0. || prev.y - bottom.y < 0.8 * dt || prev.distance_squared(bottom) > 16. {
        return None;
    }
    let before = prev.y - atmosphere::water_level(sector, prev, time - dt)?;
    let after = bottom.y - atmosphere::water_level(sector, bottom, time)?;
    if before <= 0. || after > 0. {
        return None;
    }
    let fraction = before / (before - after);
    Some(Impact {
        pos: prev.lerp(bottom, fraction),
        age: dt * (1. - fraction),
        strength: ((prev.y - bottom.y) / dt * 0.1).clamp(0.35, 1.),
        puddle: false,
    })
}

/// Shoot the crown outwards from the original contact, leaving a lower cloud
/// of mist after the coarse drops fall back. No per-droplet persistent state.
pub(crate) fn spray(out: &mut DynamicMeshes, eye: Vec3, quality: u32) {
    let hits = out.water.visible;
    for hit in &hits.slots[..hits.len] {
        let toward = eye - hit.pos;
        let dist = toward.length();
        if hit.age > 1. || dist > 42. || hit.strength < 0.1 {
            continue;
        }
        let size = hit.strength.sqrt() * if hit.puddle { 0.61 } else { 1. };
        let fade = ((42. - dist) / 18.).min(1.) * (dist / 1.5).min(1.);
        let count = if quality > 1 { 76 } else { 24 };
        let seed = hit.pos.x * 5.2 + hit.pos.z * 1.7;
        for i in 0..count {
            let a = i as f32 * 2.39996 + seed;
            let variation = (a * 12.17).sin() * 0.5 + 0.5;
            let delay = 0.5 + 0.5 * (a * 9.54).cos();
            let t = hit.age - 0.096 * delay;
            let speed = (1.28 + 3.18 * variation) * size;
            let height = (speed - 4.91 * t) * t;
            if t < 0. || height <= 0. {
                continue;
            }
            let dir = vec3(a.cos(), 0., a.sin());
            let outward = (2.38 + delay - 1.14 * variation) * size;
            let center = hit.pos + dir * (0.19 + delay * 0.22 + outward * t) + Vec3::Y * height;
            let velocity = dir * outward + Vec3::Y * (speed - 9.82 * t);
            let side = velocity.cross(toward).normalize_or(Vec3::X);
            let radius = (0.009 + 0.015 * delay) * size;
            let alpha = fade * (height * 16.).min(1.) * (1. - 0.62 * t);
            atmosphere::quad(
                out,
                center,
                side * radius,
                -velocity * 0.016,
                [0.93, 0.98, 1., alpha],
                49,
            );
            // A broken skirt of spray clings to the foot for the first
            // quarter second. Faster beads detach above it.
            if i % 4 == 0 && t < 0.28 {
                let r = size * (0.12 + 0.16 * delay);
                let opacity = alpha * (1. - t / 0.28);
                atmosphere::quad(
                    out,
                    center - Vec3::Y * height * 0.54,
                    Vec3::Y.cross(toward).normalize_or(Vec3::X) * r,
                    Vec3::Y * (0.10 + height * 0.65) + dir * r * 0.53,
                    [0.73, 0.84, 0.93, opacity],
                    41,
                );
            }
        }
        let t = hit.age - 0.05;
        let lifetime = 0.78 * size;
        if t > 0. && t < lifetime {
            let right = Vec3::Y.cross(toward).normalize_or(Vec3::X);
            let opacity = fade * (16. * t).min(1.) * (1. - t / lifetime).powi(2);
            let r = (0.42 + 2.31 * t) * size;
            for s in [-1., 1.] {
                let center = hit.pos
                    + right * (s * (0.4 + r * 0.42))
                    + Vec3::Y * r * 0.42
                    + Vec3::X * (0.42 * t);
                atmosphere::quad(
                    out,
                    center,
                    right * r,
                    Vec3::Y * r * 0.78,
                    [0.77, 0.86, 0.91, 0.69 * opacity],
                    41,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_impacts_decay_and_keep_a_strong_landing() {
        let mut contacts = WaterImpacts::default();
        for i in 0..CAPACITY {
            contacts.active.push(Impact {
                pos: Vec3::X * i as f32,
                age: 1.0,
                strength: 0.72,
                puddle: false,
            });
        }
        let hit = Impact {
            pos: vec3(4., 0.04, 7.),
            age: 0.,
            strength: 1.32,
            puddle: true,
        };
        contacts.active.push(hit);
        contacts.sample(
            &[],
            &HashMap::new(),
            (48, &[]),
            ActiveSector::Courtyard,
            0.8,
            0.8,
        );
        let uniforms = contacts.uniforms();
        assert_eq!(uniforms[0], [4., 7., 0.8, -1.32]);
        assert_eq!(uniforms[1], [0.; 4]);
        contacts.sample(
            &[],
            &HashMap::new(),
            (72, &[]),
            ActiveSector::Courtyard,
            1.2,
            0.4,
        );
        assert_eq!(contacts.uniforms(), Uniforms::default());
    }

    #[test]
    fn a_detached_limb_hits_at_the_same_speed_at_60_and_240_hz() {
        let run = |draws| {
            let mut water = WaterImpacts::default();
            let mut head = SeveredLimbDebrisSnapshot {
                id: 1,
                source_frame_id: 1,
                origin_kind: orbital_rebellion_engine::FrameModelKind::Minuteman,
                part: orbital_rebellion_engine::FramePartKind::Head,
                socket: LimbSocket::Head,
                position: vec3(-36., 0.39, 12.),
                rotation: glam::Quat::IDENTITY,
                linear_velocity: -Vec3::Y * 7.2,
                angular_velocity: Vec3::ZERO,
                salvageable_arm: None,
                remaining_armor: 0.,
                max_armor: 12.,
                mounted_weapon: None,
                mounted_shield: false,
            };
            let dt = FIXED_DT / draws as f32;
            for i in 0..=draws {
                if i == draws {
                    head.position.y -= 0.12;
                }
                water.sample(
                    &[],
                    &HashMap::new(),
                    (1 + i / draws, &[head]),
                    ActiveSector::ConcordValley,
                    FIXED_DT + dt * i as f32,
                    dt,
                );
            }
            water.uniforms()[0]
        };
        let result = run(1);
        assert!((result[3] - 0.72).abs() < 0.01);
        assert_eq!(result, run(4));
    }

    #[test]
    fn submerged_or_settled_debris_cannot_start_a_wave() {
        let sector = ActiveSector::CoastalStarFort;
        let p = vec3(60., -4.75, 8.);
        let hit = debris_entry(p + Vec3::Y, p - Vec3::Y, sector, 2., 0.1).unwrap();
        assert!((0.0..0.1).contains(&hit.age));
        assert!(
            (hit.pos.y - atmosphere::water_level(sector, p, 2. - hit.age).unwrap()).abs() < 0.02
        );
        assert!(debris_entry(p, p, sector, 2., 0.1).is_none());
        assert!(debris_entry(p - Vec3::Y, p - 2. * Vec3::Y, sector, 2., 0.1).is_none());
        assert!(debris_entry(p - Vec3::Y, p + Vec3::Y, sector, 2., 0.1).is_none());
    }

    #[test]
    fn repeated_draws_do_not_restart_a_bridge_impact() {
        let mut out = DynamicMeshes::default();
        let pos = vec3(-36., -0.15, 0.);
        for t in [0.1, 0.12, 0.55, 1.72] {
            out.water.sample(
                &[],
                &HashMap::new(),
                (1, &[]),
                ActiveSector::ConcordValley,
                t,
                0.02,
            );
            out.water.plank(pos, t);
            out.water.plank(pos + Vec3::X * 0.1, t);
            let hits = out.water.uniforms();
            assert_eq!(hits[1], [0.; 4]);
            if t < 1.68 {
                assert_eq!(hits[0][2], t);
            } else {
                assert_eq!(hits[0], [0.; 4]);
            }
            out.particle_verts.clear();
            out.particle_indices.clear();
            spray(&mut out, pos + 4. * Vec3::Z, 2);
            assert_eq!(out.particle_verts.is_empty(), t > 1.);
        }
        out.water.plank(pos, 0.1);
        out.clear_contacts();
        assert_eq!(out.water.uniforms(), Uniforms::default());
    }
}
