//! Camera-facing powder and spray are driven by contact events from the
//! structural pieces. Fast chips remain cheap enough for the integrated GPU.
use super::{
    BrokenCover, DynamicMeshes, GRAVITY, Noise, Quat, TAU, Vec3, atmosphere, bounce,
    shards::{Chip, Substance},
};

#[derive(Clone, Copy)]
pub(super) enum Hit {
    Water(Vec3),
    Split(Vec3, Substance),
    Dry(Strike),
}

#[derive(Clone, Copy)]
pub(super) struct Strike {
    pub pos: Vec3,
    pub normal: Vec3,
    /// Normal impulse per unit mass, in metres per second.
    pub speed: f32,
    pub material: Option<Substance>,
}

// Reserve room for hard landings even after a shower of small knocks.
// Count contacts by emission time so a fading burst never promotes an old
// one into view. At full quality at most 4 * 4 * 6 chips can be airborne.
#[derive(Default)]
struct Budget {
    quarter: u32,
    counts: [u32; 2],
}

impl Budget {
    fn admit(&mut self, start: f32, heavy: bool, quality: u32) -> bool {
        let quarter = (start * 4.) as u32;
        if self.quarter != quarter {
            self.quarter = quarter;
            self.counts = [0; 2];
        }
        let count = &mut self.counts[usize::from(heavy)];
        *count += 1;
        *count <= quality * 2
    }
}

impl Strike {
    fn heavy(self) -> bool {
        self.speed >= 1.65
    }

    fn draw(self, out: &mut DynamicMeshes, eye: Vec3, t: f32, quality: u32, seed: u32) {
        let strength = (self.speed / 6.).clamp(0.08, 1.);
        let life = 0.55 + 0.72 * strength;
        let distance = self.pos.distance(eye);
        if t <= 0. || t >= life || distance > 57. {
            return;
        }
        let clay = self.material == Some(Substance::FiredClay);
        let shade = if clay {
            [0.54, 0.31, 0.21]
        } else {
            [0.61, 0.488, 0.36]
        };
        let n = self.normal;
        let side = n.any_orthonormal_vector();
        let along = side.cross(n);
        let right = Vec3::Y.cross(eye - self.pos).normalize_or(Vec3::X);
        let mut rng = Noise(seed);
        let phase = TAU * rng.sample();
        // A fast front along the contact plane slows as the dust lifts.
        let travel = (1. - (-6. * t).exp()) * (0.25 + 1.13 * strength);
        let fade = ((57. - distance) / 16.).min(1.) * (distance / 2.2).min(1.);
        let opacity = (1. - t / life).powf(1.4) * (t * 24.).min(1.) * fade;
        let count = if self.heavy() { 3 } else { 1 };
        for i in 0..count {
            let (s, c) = (phase + i as f32 * TAU / count as f32).sin_cos();
            let tangent = side * c + along * s;
            let p = self.pos
                + tangent * travel * (0.52 + 0.32 * rng.sample())
                + n * (0.065 + travel * 0.17)
                + Vec3::Y * t * (0.12 + 0.42 * t)
                + Vec3::X * (0.41 * t);
            let r = (0.16 + 0.93 * travel + t * 0.33) * (0.78 + 0.34 * rng.sample());
            let h = r * (0.46 + 0.32 * t);
            atmosphere::quad(
                out,
                p,
                right * r,
                Vec3::Y * h,
                [
                    shade[0],
                    shade[1],
                    shade[2],
                    opacity * (0.30 + 0.45 * strength),
                ],
                40,
            );
        }

        let Some(kind) = self.material else { return };
        if !self.heavy() || t >= 0.72 || distance > 34. {
            return;
        }
        for i in 0..quality * 3 {
            let a = phase + i as f32 * 2.40 + rng.sample() * 0.51;
            let tangent = side * a.cos() + along * a.sin();
            let v = (n * (0.88 + 2.16 * rng.sample()) + tangent * (1.43 + 2.45 * rng.sample()))
                * strength.sqrt();
            // A floor strike rebounds on that floor, even on an elevated
            // pile. At a wall the chips fall freely below the impact.
            let offset = if n.y > 0.85 {
                let (y, travel) = bounce(0.04, v.dot(n), t);
                (v - n * v.dot(n)) * travel + n * y
            } else {
                v * t - Vec3::Y * (0.5 * GRAVITY * t * t)
            };
            let half = if clay {
                Vec3::new(0.052, 0.041, 0.035)
            } else {
                Vec3::new(0.18, 0.016, 0.024)
            } * ((0.53 + rng.sample()) * (t * 45.).min(1.) * ((0.72 - t) * 5.).min(1.));
            let spin = Quat::from_axis_angle(tangent, a + (rng.sample() - 0.5) * 26. * t);
            Chip {
                kind,
                half,
                offset: Vec3::ZERO,
                basis: Quat::IDENTITY,
                seed: rng.0,
            }
            .draw(out, self.pos + 0.04 * n + offset, spin);
        }
    }
}

struct Plume {
    pos: Vec3,
    age: f32,
    size: f32,
    wet: bool,
    brick: bool,
}

impl Plume {
    fn draw(&self, out: &mut DynamicMeshes, eye: Vec3) {
        let t = self.age;
        let span = if self.wet { 0.98 } else { 2.25 };
        if t < 0. || t > span {
            return;
        }
        let ray = eye - self.pos;
        let right = Vec3::Y.cross(ray).normalize_or(Vec3::X);
        let rise = if self.wet {
            (4.7 * t - 4.25 * t * t).max(0.)
        } else {
            0.64 * t
        };
        let r = self.size * (0.34 + 0.89 * (1. - (-3.87 * t).exp()) + 0.28 * t);
        let p = self.pos + Vec3::Y * rise + Vec3::X * 0.44 * t;
        let shade = if self.wet {
            [0.71, 0.81, 0.87]
        } else if self.brick {
            [0.47, 0.29, 0.21]
        } else {
            [0.55, 0.434, 0.335]
        };
        let alpha = (1. - t / span).powf(1.55) * (24. * t).min(1.) * (ray.length() / 2.6).min(1.);
        let (w, h, opacity, id) = if self.wet {
            (0.63, 1.1, 0.87, 41)
        } else {
            (1., 0.86, 0.48, 40)
        };
        atmosphere::quad(
            out,
            p,
            right * r * w,
            Vec3::Y * r * h,
            [shade[0], shade[1], shade[2], alpha * opacity],
            id,
        );
    }
}

pub(super) fn show(
    out: &mut DynamicMeshes,
    c: &BrokenCover,
    eye: Vec3,
    quality: u32,
    hits: &[(f32, Hit)],
) {
    let t = c.age;
    if t > 6.5 {
        return;
    }
    let brick = c.name.starts_with("Foundry") && c.name != "FoundryBalcony";
    // The water surface is independent of particle density. Reuse the fixed
    // physics timestamps instead of spawning another event on every draw.
    for &(start, hit) in hits {
        if let Hit::Water(pos) = hit {
            out.water.plank(pos, t - start);
        }
    }
    let count: u32 = match quality {
        0 => 22,
        1 => 72,
        _ => 146,
    };
    let salt = c
        .name
        .bytes()
        .fold(1129_u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let dir = c.direction.with_y(0.).normalize_or(Vec3::NEG_Z);
    let right = dir.cross(Vec3::Y);
    let burst_center = if c.name == "BreachHouseRoof" {
        c.center
    } else {
        c.impact
    };
    // Small ballistic spalls shed from the initial tear. Larger bricks
    // and split planks live in the physics world.
    if t < 1.68 {
        for k in 0..count {
            let mut rnd = Noise(salt ^ k.wrapping_mul(0x7f4a7c15));
            let dt = t - rnd.sample() * 0.13;
            if !(0.001..1.5).contains(&dt) {
                continue;
            }
            let cross = rnd.sample() * 2. - 1.;
            let start =
                burst_center + right * cross * 1.64 + Vec3::Y * (rnd.sample() - 0.48) * 3.55;
            let is_brick = if c.name.starts_with("BreachHouse") {
                start.y < 3.47 && c.name != "BreachHouseRoof"
            } else {
                brick
            };
            let speed = 2.54 + 6.22 * rnd.sample();
            let velocity = dir * (rnd.sample() * 1.32 - 0.36) * speed + right * cross * speed;
            let (y, travel) = bounce(start.y.max(0.12), speed * (0.28 + 0.64 * rnd.sample()), dt);
            let spin = (rnd.sample() - 0.5) * 15.;
            let scale = (0.23 + 0.81 * rnd.sample().powi(2))
                * (dt * 36.).min(1.)
                * ((1.5 - dt) * 3.).min(1.);
            if scale < 0.035 {
                continue;
            }
            let angle = spin * (1. - (-1.1 * dt).exp()) / 1.1;
            let rot = Quat::from_rotation_y(k as f32 * 2.39 + angle)
                * Quat::from_rotation_z(angle)
                * Quat::from_rotation_x(rnd.sample() * TAU + 0.62 * angle);
            let half = if is_brick {
                Vec3::new(
                    0.049 + 0.082 * rnd.sample(),
                    0.049,
                    0.046 + 0.042 * rnd.sample(),
                )
            } else {
                Vec3::new(
                    0.142 + 0.71 * rnd.sample().powi(2),
                    0.012 + 0.024 * rnd.sample(),
                    0.025 + 0.039 * rnd.sample(),
                )
            } * scale;
            let floor = if brick { 0.16 } else { 0. };
            let pos = start.with_y(floor + y.max((rot.inverse() * Vec3::Y).abs().dot(half)))
                + velocity * travel;
            Chip {
                kind: if is_brick {
                    Substance::FiredClay
                } else {
                    Substance::Timber
                },
                half,
                offset: Vec3::ZERO,
                basis: Quat::IDENTITY,
                seed: rnd.0,
            }
            .draw(out, pos, rot);
        }
    }
    if quality == 0 {
        return;
    }
    let mut rng = Noise(9045 ^ salt);
    for i in 0..if quality > 1 { 26 } else { 12 } {
        let a = i as f32 * 2.4;
        let v = Vec3::new(a.cos(), (rng.sample() - 0.48) * 1.3, a.sin());
        let reach = 0.45 + 1.43 * rng.sample() + t * (1.2 + 1.45 * rng.sample());
        let p = burst_center + v * reach + dir * (2.4 * t - 0.4);
        Plume {
            pos: p.with_y(p.y.max(0.26)),
            age: t - 0.22 * rng.sample(),
            size: 0.92 + 0.88 * rng.sample(),
            wet: false,
            brick,
        }
        .draw(out, eye);
    }
    let mut rng = Noise(1799 ^ salt);
    let mut budget = Budget::default();
    for (i, &(start, hit)) in hits.iter().enumerate() {
        let age = t - start;
        let size = 0.41 + rng.sample() * 0.73;
        match hit {
            Hit::Dry(strike) => {
                if budget.admit(start, strike.heavy(), quality) {
                    strike.draw(
                        out,
                        eye,
                        age,
                        quality,
                        salt ^ (i as u32).wrapping_mul(175741),
                    );
                }
            }
            Hit::Split(pos, kind) => {
                if budget.admit(start, false, quality) {
                    Plume {
                        pos,
                        age,
                        size,
                        wet: false,
                        brick: kind == Substance::FiredClay,
                    }
                    .draw(out, eye);
                }
            }
            Hit::Water(pos) => {
                if quality > 1 || i % 2 == 0 {
                    Plume {
                        pos,
                        age,
                        size,
                        wet: true,
                        brick,
                    }
                    .draw(out, eye);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wall_impacts_face_outward_and_only_hard_hits_throw_chips() {
        let impact = Strike {
            pos: Vec3::Y * 4.,
            normal: Vec3::X,
            speed: 5.,
            material: Some(Substance::FiredClay),
        };
        let mut out = DynamicMeshes::default();
        let eye = impact.pos + Vec3::Z * 5.;
        impact.draw(&mut out, eye, 0.14, 2, 55);
        assert_eq!(out.particle_verts.len(), 12);
        assert!(!out.outlined_verts.is_empty());
        for quad in out.particle_verts.as_chunks::<4>().0 {
            let center = (Vec3::from(quad[0].position) + Vec3::from(quad[2].position)) * 0.5;
            assert!((center - impact.pos).dot(impact.normal) > 0.);
        }
        let mut light = DynamicMeshes::default();
        Strike {
            speed: 0.5,
            ..impact
        }
        .draw(&mut light, eye, 0.14, 2, 55);
        assert_eq!(light.particle_verts.len(), 4);
        assert!(light.outlined_verts.is_empty());
        assert!(light.particle_verts[0].color[3] < out.particle_verts[0].color[3]);
    }

    #[test]
    fn minor_knocks_leave_room_for_late_heavy_contacts() {
        for quality in 0..=2 {
            let mut budget = Budget::default();
            for heavy in [false, true] {
                let count = (0..128)
                    .filter(|_| budget.admit(0.04, heavy, quality))
                    .count();
                assert_eq!(count, quality as usize * 2);
                assert!(!budget.admit(0.24, heavy, quality));
            }
            assert_eq!(budget.admit(0.25, true, quality), quality > 0);
        }
    }
}
