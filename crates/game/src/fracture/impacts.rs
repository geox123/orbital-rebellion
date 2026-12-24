//! Camera-facing powder and spray are driven by contact events from the
//! structural pieces. Fast chips remain cheap enough for the integrated GPU.
use super::{
    BrokenCover, DynamicMeshes, Noise, Quat, TAU, Vec3, atmosphere, bounce,
    shards::{Chip, Substance},
};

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
    hits: &[(Vec3, f32, bool)],
) {
    let t = c.age;
    if t > 6.5 {
        return;
    }
    let brick = c.name.starts_with("Foundry") && c.name != "FoundryBalcony";
    let bridge = c.name.starts_with("BridgeDeck");
    let count = match quality {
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
    // Small ballistic spalls shed from the initial tear and from later
    // collisions. Larger bricks and split planks live in the physics world.
    let spray =
        |out: &mut DynamicMeshes, origin: Vec3, age: f32, count: u32, seed: u32, strength: f32| {
            if !(0.0..1.68).contains(&age) {
                return;
            }
            for k in 0..count {
                let mut rnd = Noise(seed ^ k.wrapping_mul(0x7f4a7c15));
                let dt = age - rnd.sample() * 0.13;
                if !(0.001..1.5).contains(&dt) {
                    continue;
                }
                let cross = rnd.sample() * 2. - 1.;
                let lateral = cross * strength;
                let start = origin
                    + right * lateral * 1.64
                    + Vec3::Y * (rnd.sample() - 0.48) * 3.55 * strength;
                let is_brick = if c.name.starts_with("BreachHouse") {
                    start.y < 3.47 && c.name != "BreachHouseRoof"
                } else {
                    brick
                };
                let speed = (2.54 + 6.22 * rnd.sample()) * strength.sqrt();
                let velocity = dir * (rnd.sample() * 1.32 - 0.36) * speed + right * cross * speed;
                let (y, travel) =
                    bounce(start.y.max(0.12), speed * (0.28 + 0.64 * rnd.sample()), dt);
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
        };
    let burst_center = if c.name == "BreachHouseRoof" {
        c.center
    } else {
        c.impact
    };
    spray(out, burst_center, t, count, salt, 1.);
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
    for (i, &(p, start, wet)) in hits.iter().enumerate() {
        let age = t - start;
        let size = 0.41 + rng.sample() * 0.73;
        if (quality == 1 && i % 2 != 0) || age > 2.3 {
            continue;
        }
        if !wet && i < 48 && i % 2 == 0 {
            spray(
                out,
                p,
                age,
                if quality > 1 { 5 } else { 2 },
                salt ^ (i as u32).wrapping_mul(175741),
                0.25,
            );
        }
        Plume {
            pos: p,
            age,
            size,
            wet,
            brick,
        }
        .draw(out, eye);
        if bridge && wet && age > 0. && age < 1.3 {
            let r = 0.13 + 1.96 * age;
            for j in 0..10 {
                let a = j as f32 * TAU / 10. + i as f32;
                let ring = Vec3::new(a.cos(), 0., a.sin());
                let center = p + ring * r + Vec3::Y * 0.057;
                atmosphere::quad(
                    out,
                    center,
                    ring.cross(Vec3::Y) * r * 0.35,
                    ring * 0.11,
                    [0.87, 0.93, 0.98, (1.3 - age) * 0.29],
                    41,
                );
            }
        }
    }
}
