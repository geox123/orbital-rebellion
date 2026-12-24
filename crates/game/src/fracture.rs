//! Cosmetic timber breakage. Sample from the simulation clock so slow motion,
//! camera changes, and replay frames all produce the same debris positions.

mod collapse;
mod edges;
mod impacts;
mod seams;
mod sections;
mod shards;
mod volume;
pub(crate) use collapse::{DebrisWorld, Structure};

use glam::{Quat, Vec3};
use orbital_rebellion_engine::{BrokenCover, SceneMesh, SceneVertex};
use std::f32::consts::{FRAC_PI_2, TAU};

use crate::{
    atmosphere,
    combat_visuals::{DynamicMeshes, append_oriented_box},
};

// Authored in sector_art.py::courtyard_props. The smaller upper crate comes
// first so its bottom trim, which overlaps the support, stays with its shell.
const CRATES: [(&str, Vec3, f32); 4] = [
    ("CrateWestA", Vec3::new(-9.8, 0.5, -0.8), 0.5),
    ("CrateWestB", Vec3::new(-8.6, 0.38, -0.4), 0.38),
    ("CrateEastB", Vec3::new(9.6, 1.48, -0.9), 0.38),
    ("CrateEastA", Vec3::new(9.6, 0.55, -0.9), 0.55),
];

/// Classify the crate shell and its trim in the shared workshop mesh once at load.
pub fn cover_at(mesh: &SceneMesh, tri: &[u32]) -> Option<&'static str> {
    if let Some(tag) = structure_at(mesh, tri) {
        return Some(tag);
    }
    if mesh.name != "WellAndWorkshop" {
        if !mesh.name.starts_with("Crate") {
            return None;
        }
        return CRATES.iter().find(|c| c.0 == mesh.name).map(|c| c.0);
    }
    let p = tri
        .iter()
        .map(|&i| Vec3::from_array(mesh.vertices[i as usize].position))
        .sum::<Vec3>()
        / 3.0;
    CRATES
        .iter()
        .find(|&&(_, center, half)| {
            let d = (p - center).abs();
            d.y < half + 0.03 && d.x.max(d.z) < half + 0.085
        })
        .map(|c| c.0)
}

// UV-mapped equipment materials keep the grain attached to the spinning pieces.
const WOOD: u32 = 17;
const IRON: u32 = 15;
const GRAVITY: f32 = 12.0;

struct Noise(u32);

impl Noise {
    fn sample(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16_777_216.0
    }
}

// Return height above the resting plane, and elapsed motion with a tangential
// speed loss at each impact. Two small rebounds end in a completely still pose.
fn bounce(mut height: f32, mut speed: f32, mut time: f32) -> (f32, f32) {
    let mut travel = 0.;
    let mut friction = 1.;
    for _ in 0..3 {
        let hit_speed = (speed * speed + 2. * GRAVITY * height).sqrt();
        let flight = (speed + hit_speed) / GRAVITY;
        travel += time.min(flight) * friction;
        if time < flight {
            return (height + (speed - 0.5 * GRAVITY * time) * time, travel);
        }
        time -= flight;
        height = 0.;
        speed = hit_speed * 0.29;
        friction *= 0.35;
    }
    (0., travel)
}

struct Fragment {
    center: Vec3,
    rotation: Quat,
    half: Vec3,
    tint: Vec3,
    material: u32,
}

impl Fragment {
    fn face(&self, out: &mut DynamicMeshes, points: [Vec3; 4], tint: Vec3) {
        let base = out.outlined_verts.len() as u32;
        let normal = (self.rotation * (points[1] - points[0]).cross(points[2] - points[0]))
            .normalize()
            .to_array();
        for local in points {
            out.outlined_verts.push(SceneVertex {
                position: (self.center + self.rotation * local).to_array(),
                normal,
                outline_normal: normal,
                uv: [local.x + self.half.x, local.z + local.y + self.half.z],
                color: tint.extend(1.).to_array(),
                material_id: self.material | volume::DETACHED,
            });
        }
        out.outlined_indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn draw(&self, out: &mut DynamicMeshes, noise: &mut Noise, chip: bool) {
        let strap = self.material == IRON;
        let cuts = if strap || chip { 1 } else { 5 };
        let end = if strap || chip {
            self.tint * 1.08
        } else {
            Vec3::new(0.57, 0.31, 0.132)
        };
        let h = self.half;
        // Uneven splinters at the exposed end, dark weathering on the wide faces.
        let mut last = [Vec3::ZERO; 4];
        for i in 0..=cuts {
            let z = h.z * (2. * i as f32 / cuts as f32 - 1.);
            let notch = if strap {
                0.
            } else if i % 2 == 0 {
                0.22 + 0.39 * noise.sample()
            } else {
                0.06 * noise.sample()
            };
            let x = h.x * (1. - notch);
            let ring = [
                Vec3::new(-h.x, -h.y, z),
                Vec3::new(x, -h.y, z),
                Vec3::new(x, h.y, z),
                Vec3::new(-h.x, h.y, z),
            ];
            if i == 0 {
                self.face(out, [ring[3], ring[2], ring[1], ring[0]], self.tint * 0.78);
            } else {
                let grain = self.tint * (0.92 + 0.16 * noise.sample());
                for (j, color) in [grain, end, grain, self.tint * 0.72]
                    .into_iter()
                    .enumerate()
                {
                    let k = (j + 1) % 4;
                    self.face(out, [last[j], last[k], ring[k], ring[j]], color);
                }
            }
            last = ring;
        }
        self.face(out, last, self.tint * 0.85);
        if strap {
            append_oriented_box(
                &mut out.outlined_verts,
                &mut out.outlined_indices,
                self.center + self.rotation * Vec3::new(-h.x * 0.73, h.y, 0.),
                self.rotation,
                Vec3::new(0.015, 0.007, 0.015),
                [0.23, 0.22, 0.20, 1.],
            );
        }
    }
}

pub fn append(out: &mut DynamicMeshes, broken: &[BrokenCover], quality: u32) {
    edges::append(out, broken);
    for c in broken.iter().filter(|c| c.name.starts_with("Crate")) {
        let age = c.age.max(0.);
        let half = c.half_extents.max_element();
        let seed = c
            .name
            .bytes()
            .fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        let mut rng = Noise(seed);
        let chips = match quality {
            0 => 0,
            1 => 14,
            _ => 32,
        };
        // Five parts from each wall, four lid boards, and short-lived slivers.
        for i in 0..24 + chips {
            let chip = i >= 24;
            if chip && age > 1.55 {
                break;
            }
            let side = i % 4;
            let row = i / 4;
            let basis = c.rotation * Quat::from_rotation_y(side as f32 * FRAC_PI_2);
            let (pivot, tilt, size, tint) = match row {
                0..=2 => (
                    Vec3::new((row as f32 - 1.) * 0.64, rng.sample() * 0.56 - 0.28, 0.92),
                    FRAC_PI_2,
                    Vec3::new(0.48 + rng.sample() * 0.24, 0.042, 0.29),
                    Vec3::new(0.27, 0.124, 0.053),
                ),
                3 => (
                    Vec3::new(0., if side % 2 == 0 { 0.85 } else { -0.85 }, 1.),
                    0.,
                    Vec3::new(0.74, 0.069, 0.12),
                    Vec3::new(0.14, 0.066, 0.034),
                ),
                4 => (
                    Vec3::new(0.81, 0.15, 1.02),
                    FRAC_PI_2,
                    Vec3::new(0.63, 0.021, 0.055),
                    Vec3::new(0.054, 0.051, 0.046),
                ),
                5 => (
                    Vec3::new(0., 0.96, 0.66),
                    0.,
                    Vec3::new(0.72, 0.051, 0.23),
                    Vec3::new(0.23, 0.109, 0.053),
                ),
                _ => (
                    Vec3::new(rng.sample() - 0.5, rng.sample() - 0.35, 0.63),
                    rng.sample() * TAU,
                    Vec3::new(0.04 + rng.sample() * 0.15, 0.009, 0.019),
                    Vec3::new(0.57, 0.34, 0.14),
                ),
            };
            let start = c.center + basis * (pivot * half);
            let mut extent = size * half;
            if chip {
                extent *= ((1.55 - age) * 3.5).clamp(0., 1.);
                if extent.x < 0.001 {
                    continue;
                }
            }
            let speed = (0.43 + 1.49 * rng.sample()) * if chip { 2.5 } else { 1. };
            let velocity = basis * Vec3::new((rng.sample() - 0.5) * 2.2, 0., speed);
            let up = 1.2 + 2.6 * rng.sample() + if chip { 1.8 } else { 0. };
            let mut rise = (start.y - extent.y).max(0.);
            let mut floor = 0.;
            // Keep inward-falling pieces on the lower crate until it also breaks.
            if c.name == "CrateEastB" {
                let ledge = c.center.y - c.half_extents.y;
                let fall = (rise - ledge).max(0.);
                let edge = start + velocity * bounce(fall, up, 5.).1 - c.center;
                let support = broken.iter().find(|b| b.name == "CrateEastA");
                if edge.x.abs().max(edge.z.abs()) < 0.53 && support.is_none_or(|b| b.age < age) {
                    floor = bounce(ledge, 0., support.map_or(0., |b| b.age)).0;
                    rise = fall;
                }
            }
            let (y, travel) = bounce(rise, up, age);
            let spin = (rng.sample() - 0.5) * (if chip { 20. } else { 12. });
            let hit = (up + (up * up + 2. * GRAVITY * rise).sqrt()) / GRAVITY;
            let turn = age.min(hit);
            let tumble = Quat::from_rotation_x(spin * turn)
                * Quat::from_rotation_z(tilt + 5. * turn)
                * Quat::from_rotation_x(if row == 5 { 0. } else { FRAC_PI_2 });
            let settle = ((age - hit) / 0.23).clamp(0., 1.);
            let flat = Quat::from_rotation_x((rng.sample() - 0.5) * 0.23);
            let rotation =
                basis * Quat::from_rotation_y(spin * travel * 0.53) * tumble.slerp(flat, settle);
            let mut center = start + velocity * travel;
            // The practice walls are directly behind the crates. Deflect
            // fragments back into the open lane on contact.
            if center.z < -1.74 {
                center.z = -1.74 + (-1.74 - center.z) * 0.31;
            }
            let clearance = (rotation.inverse() * Vec3::Y).abs().dot(extent);
            center.y = floor + (y + extent.y).max(clearance) + 0.004 + 0.012 * rng.sample();
            Fragment {
                center,
                rotation,
                half: extent,
                tint: tint * (0.78 + 0.4 * rng.sample()),
                material: if row == 4 { IRON } else { WOOD },
            }
            .draw(out, &mut rng, chip);
        }
        if quality > 0 && age < 1.25 {
            dust(out, c, quality, Noise(seed ^ 0x94bf_a154));
        }
    }
}

fn dust(out: &mut DynamicMeshes, c: &BrokenCover, quality: u32, mut rng: Noise) {
    let age = c.age;
    for _ in 0..if quality > 1 { 20 } else { 10 } {
        let angle = rng.sample() * TAU;
        let radial = Vec3::new(angle.sin(), 0., angle.cos());
        let reach = 0.24 + age * (0.37 + 1.1 * rng.sample());
        let center = c.center + radial * reach + Vec3::Y * (rng.sample() - 0.48 + 0.78 * age);
        let r = (0.23 + 0.55 * age) * (0.72 + 0.63 * rng.sample());
        let alpha = 0.32 * (1. - age / 1.25).powi(2);
        atmosphere::quad(
            out,
            center,
            radial * r,
            Vec3::Y * r,
            [0.44, 0.29, 0.157, alpha],
            20,
        );
    }
}

pub fn charge_time(sim: &orbital_rebellion_engine::HeadlessSimulation) -> Option<f32> {
    let frame = sim.active_frame()?;
    if frame.kind != orbital_rebellion_engine::FrameModelKind::IronwallSapper {
        return None;
    }
    sim.broken_cover()
        .iter()
        .rev()
        .find(|b| {
            !b.name.starts_with("Crate")
                && b.age < 0.72
                && (b.impact - frame.position).with_y(0.).length() < 12.
        })
        .map(|b| b.age)
        .or_else(|| sim.time_to_breach().map(|t| -t))
}

const SPANS: [&str; 3] = ["BridgeDeck0", "BridgeDeck1", "BridgeDeck2"];
const PIERS: [&str; 5] = [
    "FoundryNorthBay0",
    "FoundryNorthBay1",
    "FoundryNorthBay2",
    "FoundryNorthBay3",
    "FoundryNorthBay4",
];
const WORKSHOP: [&str; 5] = [
    "BreachHouseWest",
    "BreachHouseEast",
    "BreachHouseFront",
    "BreachHouseBack",
    "BreachHouseRoof",
];
const MILL: [&str; 4] = [
    "FoundryChimney",
    "FoundryBalcony",
    "FoundrySouthWallWest",
    "FoundrySouthWallEast",
];

fn structure_at(mesh: &SceneMesh, tri: &[u32]) -> Option<&'static str> {
    let name = mesh.name.as_str();
    let centroid = || {
        tri.iter()
            .map(|&i| Vec3::from(mesh.vertices[i as usize].position))
            .sum::<Vec3>()
            / 3.
    };
    match name {
        "Cooperage" => {
            let p = centroid();
            Some(
                WORKSHOP[if p.y > 6.61 {
                    4
                } else if p.x < 6.78 {
                    0
                } else if p.x > 11.22 {
                    1
                } else if p.z > 10.3 {
                    2
                } else {
                    3
                }],
            )
        }
        "MillYard" | "AbandonedFreight" => {
            let p = centroid();
            if p.x.abs() > 15.5 || p.z.abs() > 16. {
                return None;
            }
            if p.z < -4.5 {
                Some(PIERS[((p.x + 11.) / 4.4).floor().clamp(0., 4.) as usize])
            } else if p.z > 9. {
                Some(MILL[if p.x > 0. { 3 } else { 2 }])
            } else {
                None
            }
        }
        "ChimneyIronwork" => Some(MILL[0]),
        "BalconyBracing" => Some(MILL[1]),
        "BridgeTrusses" => {
            let v = centroid();
            (v.z.abs() < 5.99
                && (v.x + 36.).abs() < 10.87
                && !mesh
                    .material_name
                    .as_deref()
                    .is_some_and(|m| m.starts_with("stone") && v.y < 1.45))
            .then_some(SPANS[((v.x + 46.) * 0.15).floor().clamp(0., 2.) as usize])
        }
        n if n.starts_with("BridgeWall")
            || n.starts_with("BridgeRoof")
            || n.starts_with("BridgeDeck") =>
        {
            SPANS.get(n.chars().last()?.to_digit(10)? as usize).copied()
        }
        n if n.starts_with("Foundry") => PIERS.into_iter().chain(MILL).find(|&k| k == n),
        _ => None,
    }
}

pub fn shake(mut camera: crate::CameraView, broken: &[BrokenCover]) -> crate::CameraView {
    for b in broken.iter().filter(|c| {
        is_root(&c.name) && c.age < 2.4 && c.name != "BreachHouseRoof" && c.name != "FoundryBalcony"
    }) {
        let f = b.age;
        let d = camera.eye.distance(b.impact);
        let wave =
            (1. - (-62. * f).exp()) * (-5.65 * f).exp() + 0.38 * (-8. * (f - 1.22).abs()).exp();
        let amplitude = wave / (1. + (d / 18.).powi(2));
        camera.eye.y += amplitude * 0.116 * (f * 43.).sin();
        camera.pitch += amplitude * 0.027 * (f * 33.).sin();
        camera.roll += amplitude * 0.019 * (f * 26.).sin();
    }
    camera
}

pub fn is_root(name: &str) -> bool {
    WORKSHOP.contains(&name)
        || PIERS.contains(&name)
        || SPANS.contains(&name)
        || MILL.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbital_rebellion_engine::SectorScene;
    use std::path::Path;

    #[test]
    fn courtyard_crates_keep_shell_bracing_straps_and_studs_together() {
        let scene = SectorScene::load_glb(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenes/colonial_courtyard.glb"),
        )
        .unwrap();
        let mut counts = [[0usize; 4]; 4];
        for mesh in &scene.meshes {
            for tri in mesh.indices.as_chunks::<3>().0 {
                if let Some(name) = cover_at(mesh, tri).filter(|k| k.starts_with("Crate")) {
                    let index = CRATES.iter().position(|c| c.0 == name).unwrap();
                    let kind = match mesh.material_name.as_deref() {
                        Some("timber_pine") => 0,
                        Some("timber_oak") => 1,
                        Some("metal_Iron") => 2,
                        Some("metal_Pewter") => 3,
                        _ => panic!("unrelated mesh in {name}"),
                    };
                    counts[index][kind] += 1;
                }
            }
        }
        assert_eq!(counts, [[12, 136, 96, 256]; 4]);
    }

    fn fragments(time: f32, quality: u32) -> DynamicMeshes {
        let mut mesh = DynamicMeshes::default();
        let broken = CRATES.map(|(name, center, half)| BrokenCover {
            name: name.into(),
            center,
            half_extents: Vec3::splat(half),
            rotation: Quat::IDENTITY,
            impact: center,
            direction: Vec3::NEG_Z,
            age: time,
        });
        append(&mut mesh, &broken, quality);
        mesh
    }

    #[test]
    fn spinning_debris_comes_to_rest_and_respects_particle_settings() {
        let first = fragments(0.2, 2);
        let low = fragments(0.2, 0);
        let settled = fragments(3., 2);
        assert!(!first.particle_indices.is_empty());
        assert!(low.particle_indices.is_empty() && settled.particle_indices.is_empty());
        assert!(first.outlined_indices.len() > low.outlined_indices.len());
        assert_eq!(low.outlined_indices, settled.outlined_indices);
        let positions = |m: &DynamicMeshes| {
            m.outlined_verts
                .iter()
                .map(|v| v.position)
                .collect::<Vec<_>>()
        };
        assert_ne!(positions(&low), positions(&settled));
        assert_eq!(positions(&settled), positions(&fragments(30., 0)));
        for v in &settled.outlined_verts {
            assert!(Vec3::from_array(v.position).is_finite());
            assert!((-0.01..0.15).contains(&v.position[1]));
            assert!(Vec3::from_array(v.normal).is_normalized());
        }
    }
}
