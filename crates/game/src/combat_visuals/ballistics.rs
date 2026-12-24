//! Short-lived surface reactions from confirmed Frame shots. The engine
//! reports the ray endpoint whether it hit destructible cover, ordinary
//! ground, a combatant or nothing. Require contact with a solid triangle
//! before emitting a chip and never attach a decal to a vanished wall.
use super::{DynamicMeshes, TracerSnapshot, append_oriented_box};
use crate::atmosphere::quad;
use glam::{Quat, Vec3, vec3};
use orbital_rebellion_engine::SectorScene;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Material {
    Timber,
    Brick,
    Stone,
    Soil,
    Metal,
}

struct Face {
    a: Vec3,
    ab: Vec3,
    ac: Vec3,
    normal: Vec3,
    material: Material,
}

impl Face {
    fn contains(&self, p: Vec3) -> bool {
        let hit = p - self.a;
        if self.normal.dot(hit).abs() > 0.008 {
            return false;
        }
        // Oriented area tests in the face plane. The ray may land
        // exactly on the common edge of two triangles.
        self.ab.cross(hit).dot(self.normal) >= -0.0001
            && hit.cross(self.ac).dot(self.normal) >= -0.0001
            && (self.ac - self.ab).cross(hit - self.ab).dot(self.normal) >= -0.0001
    }
}

#[derive(Default)]
pub(super) struct Impacts {
    faces: Vec<Face>,
    bursts: Vec<Burst>,
}

impl Impacts {
    pub fn new(scene: &SectorScene) -> Self {
        let mut faces = Vec::new();
        for mesh in &scene.meshes {
            if !scene.colliders.iter().any(|c| c.name == mesh.name) {
                continue;
            }
            let name = mesh.material_name.as_deref().unwrap_or("");
            let material = match name.split('_').next().unwrap_or("") {
                "timber" => Material::Timber,
                "brick" => Material::Brick,
                "grass" | "dirt" => Material::Soil,
                "cobble" | "stone" | "shingle" => Material::Stone,
                "metal" | "CrownPorcelain" => Material::Metal,
                _ => continue,
            };
            for ids in mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = ids.map(|i| Vec3::from_array(mesh.vertices[i as usize].position));
                let ab = b - a;
                let ac = c - a;
                if let Some(normal) = ab.cross(ac).try_normalize() {
                    faces.push(Face {
                        a,
                        ab,
                        ac,
                        normal,
                        material,
                    });
                }
            }
        }
        Self {
            faces,
            bursts: Vec::new(),
        }
    }

    pub fn clear_bursts(&mut self) {
        self.bursts.clear();
    }

    pub fn record(&mut self, origin: Vec3, end: Vec3) {
        let Some(dir) = (end - origin).try_normalize() else {
            return;
        };
        let Some(face) = self.faces.iter().find(|face| face.contains(end)) else {
            return;
        };
        let normal = if face.normal.dot(dir) > 0. {
            -face.normal
        } else {
            face.normal
        };
        self.bursts.push(Burst {
            origin,
            end,
            normal,
            material: face.material,
            age: None,
        });
    }

    pub fn matches(&self, t: &TracerSnapshot) -> bool {
        self.bursts.iter().any(|b| b.matches(t))
    }
}

const DURATION: f32 = 0.52;

#[derive(Clone, Copy)]
struct Burst {
    origin: Vec3,
    end: Vec3,
    normal: Vec3,
    material: Material,
    age: Option<f32>,
}

pub(super) fn advance(out: &mut DynamicMeshes, tracers: &[TracerSnapshot], quality: u32) {
    // Confirm each event against the original ballistic ray, before
    // replacing the tracer's start with the animated muzzle. The slower
    // chips coast briefly after the 140 ms tracer has gone.
    let dt = out.delta;
    out.impacts.bursts.retain_mut(|burst| {
        let age = match burst.age {
            Some(age) => age + dt,
            None => {
                let Some(t) = tracers
                    .iter()
                    .filter(|t| burst.matches(t))
                    .min_by(|a, b| a.age.total_cmp(&b.age))
                else {
                    return false;
                };
                t.age
            }
        };
        burst.age = Some(age);
        age < DURATION
    });
    if quality == 0 {
        return;
    }
    for i in 0..out.impacts.bursts.len() {
        let burst = out.impacts.bursts[i];
        burst.draw(out, quality.min(2));
    }
}

impl Burst {
    fn matches(&self, t: &TracerSnapshot) -> bool {
        self.origin == t.start && self.end == t.end
    }

    fn draw(self, out: &mut DynamicMeshes, quality: u32) {
        let to_eye = out.eye - self.end;
        if !(0.65..100. * 100.).contains(&to_eye.length_squared()) {
            return;
        }
        let t = self.age.unwrap_or(0.);
        let eye = to_eye.normalize();
        let right = Vec3::Y.cross(eye).normalize_or(Vec3::X);
        let up = eye.cross(right);
        let normal = self.normal;
        let side = normal.any_orthonormal_vector();
        let along = normal.cross(side);
        let p = self.end + normal * 0.035;
        let (dust, color, sparks) = match self.material {
            Material::Timber => (vec3(0.55, 0.379, 0.217), vec3(0.34, 0.143, 0.041), 2),
            Material::Brick => (vec3(0.46, 0.238, 0.154), vec3(0.258, 0.065, 0.028), 5),
            Material::Stone => (vec3(0.356, 0.339, 0.314), vec3(0.195, 0.179, 0.163), 4),
            Material::Soil => (vec3(0.232, 0.161, 0.084), vec3(0.094, 0.061, 0.033), 0),
            Material::Metal => (vec3(0.24, 0.231, 0.222), vec3(0.115, 0.128, 0.146), 9),
        };
        let seed = self.end.dot(vec3(11.7, 1.34, 9.71));
        if t < 0.09 && sparks > 0 {
            let fade = (1. - t / 0.09).powi(2);
            let r = 0.12 + 0.27 * fade;
            quad(out, p, right * r, up * r, [5.6, 2.55, 0.8, fade], 20);
            for i in 0..quality * sparks {
                let a = seed + i as f32 * 2.39996;
                let v = (side * a.cos() + along * a.sin()) * (4.6 + 2.3 * (a * 1.361).cos())
                    + normal * 3.7;
                let across = eye.cross(v).normalize_or(right);
                quad(
                    out,
                    p + v * t,
                    v * (0.01 + fade * 0.013),
                    across * 0.022,
                    [5.1, 1.48, 0.24, fade.sqrt()],
                    20,
                );
            }
        }
        let life = 1. - t / DURATION;
        for i in 0..quality * 3 {
            let a = seed + i as f32 * 2.39;
            let radius = 0.126 + 0.82 * t;
            let velocity = normal * (0.57 + 0.22 * a.sin())
                + side * a.sin() * 0.67
                + along * a.cos() * 0.67
                + Vec3::Y * 0.43;
            let center = p + velocity * t;
            let alpha = if self.material == Material::Metal {
                0.17
            } else {
                0.49
            };
            quad(
                out,
                center,
                right * radius,
                up * radius * 0.91,
                dust.extend(life * alpha).to_array(),
                40,
            );
        }
        for i in 0..quality * 5 {
            let a = seed + 2.39 * i as f32;
            let speed = 1.5 + 0.94 * (1.724 * a).sin();
            let vel = normal * (1.62 + 0.89 * (3.1 * a).cos())
                + (side * a.cos() + along * a.sin()) * speed
                + Vec3::Y * 0.75;
            let center = p + vel * t - Vec3::Y * (6. * t * t);
            // Retire a pebble on re-entry into the struck plane.
            if (center - self.end).dot(normal) < 0. {
                continue;
            }
            let spin = Quat::from_rotation_y(a + t * 17.) * Quat::from_rotation_z(a * 2. - t * 12.);
            let half = if self.material == Material::Timber {
                vec3(0.128, 0.016, 0.023)
            } else {
                vec3(0.052, 0.029, 0.034)
            };
            let size = (0.71 + 0.31 * (2.57 * a).cos()) * (life * 3.1).min(1.);
            let tint = color * (1.14 + 0.6 * (a * 1.61).sin());
            append_oriented_box(
                &mut out.outlined_verts,
                &mut out.outlined_indices,
                center,
                spin,
                half * size,
                tint.extend(1.).to_array(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbital_rebellion_engine::{ColliderSpec, WeaponKind};

    #[test]
    fn frame_hits_require_a_tracer_and_contact_with_an_authored_surface() {
        for (scene, part, kind) in [
            ("colonial_courtyard", "BreachHouseFront", Material::Timber),
            ("concord_valley", "FoundryNorthBay2", Material::Brick),
            ("concord_valley", "BridgeWallSouth1", Material::Timber),
            ("colonial_courtyard", "CourtyardFloor", Material::Stone),
        ] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../assets/scenes/{scene}.glb"));
            let scene = SectorScene::load_glb(path).unwrap();
            let mut out = DynamicMeshes::for_scene(&scene);
            let collider = scene.colliders.iter().find(|c| c.name == part).unwrap();
            let ColliderSpec::Cuboid {
                center,
                rotation,
                half_extents,
            } = collider.spec
            else {
                panic!()
            };
            let axis = if kind == Material::Stone {
                Vec3::Y
            } else {
                Vec3::Z
            };
            let hit = center + rotation * (axis * half_extents);
            let start = hit + rotation * axis * 4.;
            let tracer = TracerSnapshot {
                start,
                end: hit,
                age: 0.033,
                lifetime: 0.14,
                hit_target: false,
                weapon: WeaponKind::PilotRailMusket,
            };
            out.eye = start;
            out.frame_shot(42, start, hit + rotation * axis * 0.45);
            assert!(out.impacts.bursts.is_empty());
            out.frame_shot(42, start, hit);
            assert_eq!(out.impacts.bursts[0].material, kind);
            advance(&mut out, &[], 2);
            assert!(out.particle_verts.is_empty());
            out.frame_shot(42, start, hit);
            advance(&mut out, &[tracer], 0);
            assert!(out.particle_verts.is_empty() && out.outlined_verts.is_empty());
            advance(&mut out, &[tracer], 1);
            assert!(!out.particle_verts.is_empty() && !out.outlined_verts.is_empty());
            out.clear();
            out.delta = 0.65;
            advance(&mut out, &[], 2);
            assert!(out.impacts.bursts.is_empty() && out.particle_verts.is_empty());
        }
    }
}
