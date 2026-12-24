//! Contacts are captured before damage can remove the struck surface. Match
//! the tracer's original muzzle, never the animated hands or the Pilot's eye.
use super::{DynamicMeshes, TracerSnapshot};
use crate::atmosphere::quad;
use glam::{Quat, Vec3, vec3};
use orbital_rebellion_engine::{BrokenCover, ColliderSpec, SceneVertex, SectorScene, ShotContact};

const DURATION: f32 = 0.54;
const MARK_LIFE: f32 = 4.0;
const CAPACITY: usize = 48;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Material {
    Timber,
    Brick,
    Stone,
    Soil,
    Metal,
    Armor,
    Shield,
    Canvas,
    Cloth,
}

struct Surface {
    name: String,
    material: Material,
    bounds: Option<(Vec3, Quat, Vec3)>,
}

#[derive(Default)]
pub(crate) struct Impacts {
    surfaces: Vec<Option<Surface>>,
    bursts: Vec<Burst>,
}

impl Impacts {
    pub fn new(scene: &SectorScene) -> Self {
        // Preserve collider indices even when a mesh has no supported finish.
        let surfaces = scene
            .colliders
            .iter()
            .map(|collider| {
                let mesh = scene.meshes.iter().find(|m| m.name == collider.name)?;
                let material = match mesh.material_name.as_ref()?.split('_').next()? {
                    "timber" => Material::Timber,
                    "brick" => Material::Brick,
                    "grass" | "dirt" => Material::Soil,
                    "cobble" | "stone" | "shingle" => Material::Stone,
                    "metal" | "CrownPorcelain" => Material::Metal,
                    _ => return None,
                };
                let bounds = match collider.spec {
                    ColliderSpec::Cuboid {
                        center,
                        rotation,
                        half_extents,
                    } => Some((center, rotation.inverse(), half_extents)),
                    _ => None,
                };
                Some(Surface {
                    name: collider.name.clone(),
                    material,
                    bounds,
                })
            })
            .collect();
        Self {
            surfaces,
            bursts: Vec::with_capacity(CAPACITY),
        }
    }

    pub fn clear_bursts(&mut self) {
        self.bursts.clear();
    }

    pub fn record(
        &mut self,
        contact: ShotContact,
        origin: Vec3,
        muzzle: Vec3,
        end: Vec3,
        frame: bool,
    ) {
        let Some(direction) = (end - origin).try_normalize() else {
            return;
        };
        let (material, normal, mark) = match contact {
            ShotContact::Scenery { collider, normal } => {
                let Some(Some(surface)) = self.surfaces.get(collider) else {
                    return;
                };
                let Some(n) = normal.try_normalize() else {
                    return;
                };
                let n = if n.dot(direction) > 0. { -n } else { n };
                (surface.material, n, surface.bounds.map(|_| collider))
            }
            ShotContact::Armor => (Material::Armor, -direction, None),
            ShotContact::Shield => (Material::Shield, -direction, None),
            ShotContact::Dummy => (Material::Canvas, -direction, None),
            ShotContact::Infantry => (Material::Cloth, -direction, None),
        };
        if self.bursts.len() == CAPACITY {
            self.bursts.remove(0);
        }
        self.bursts.push(Burst {
            muzzle,
            end,
            normal,
            material,
            direction,
            frame,
            mark,
            age: None,
        });
    }

    pub fn matches(&self, t: &TracerSnapshot) -> bool {
        self.bursts
            .iter()
            .rev()
            .any(|b| b.matches(t) && b.age.is_some_and(|age| age < DURATION))
    }
}

#[derive(Clone, Copy)]
struct Burst {
    muzzle: Vec3,
    end: Vec3,
    normal: Vec3,
    direction: Vec3,
    material: Material,
    mark: Option<usize>,
    frame: bool,
    age: Option<f32>,
}

pub(super) fn advance(
    out: &mut DynamicMeshes,
    tracers: &[TracerSnapshot],
    quality: u32,
    subtick: f32,
) {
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
                t.age + subtick
            }
        };
        burst.age = Some(age);
        age < if burst.mark.is_some() {
            MARK_LIFE
        } else {
            DURATION
        }
    });
    if quality == 0 {
        return;
    }
    for i in 0..out.impacts.bursts.len() {
        let burst = out.impacts.bursts[i];
        if burst.age.is_some_and(|a| a < DURATION) {
            burst.draw(out, quality.min(2));
        }
    }
}

/// Restrict chips in the finish to the struck plane. Drop the mark on breach,
/// and skip thin edges where a full quad would hang in midair.
pub(crate) fn append_marks(out: &mut DynamicMeshes, broken: &[BrokenCover]) {
    for i in 0..out.impacts.bursts.len() {
        let b = out.impacts.bursts[i];
        let Some(index) = b.mark else { continue };
        let Some(surface) = &out.impacts.surfaces[index] else {
            continue;
        };
        let Some((center, inverse, extent)) = surface.bounds else {
            continue;
        };
        let dist = out.eye.distance(b.end);
        if dist > 32. || broken.iter().any(|piece| piece.name == surface.name) {
            continue;
        }
        let r = if b.frame { 0.146 } else { 0.064 };
        let n = b.normal;
        let side = b
            .direction
            .cross(n)
            .normalize_or(n.any_orthonormal_vector());
        let u = side * r;
        let v = n.cross(u) * (1.48 - 0.48 * b.direction.dot(n).abs());
        let local = (inverse * (b.end - center)).abs();
        let reach = (inverse * u).abs() + (inverse * v).abs();
        if (local + reach - extent).max_element() > 0.001 {
            continue;
        }
        let color = match b.material {
            Material::Timber => vec3(0.49, 0.26, 0.10),
            Material::Brick => vec3(0.36, 0.16, 0.082),
            Material::Metal => vec3(0.5, 0.55, 0.6),
            _ => vec3(0.27, 0.25, 0.22),
        };
        let fade =
            ((MARK_LIFE - b.age.unwrap_or_default()) * 1.5).min(1.) * ((32. - dist) / 12.).min(1.);
        quad(
            out,
            b.end + n * 0.003,
            u,
            v,
            color.extend(fade).to_array(),
            51,
        );
    }
}

impl Burst {
    fn matches(&self, t: &TracerSnapshot) -> bool {
        self.muzzle == t.start && self.end == t.end
    }

    fn draw(self, out: &mut DynamicMeshes, quality: u32) {
        let to_eye = out.eye - self.end;
        if !(0.65..100. * 100.).contains(&to_eye.length_squared()) {
            return;
        }
        let t = self.age.unwrap_or_default();
        let eye = to_eye.normalize();
        let right = Vec3::Y.cross(eye).normalize_or(Vec3::X);
        let up = eye.cross(right);
        let n = self.normal;
        let side = n.any_orthonormal_vector();
        let along = n.cross(side);
        let p = self.end + n * 0.026;
        let size = if self.frame { 1.18 } else { 0.62 };
        let seed = self.end.dot(vec3(11.7, 1.34, 9.71));
        // Glancing shots spray along the surface. The normal component
        // separates the debris from the original face, including on slopes.
        let slide = self.direction - n * self.direction.dot(n);
        let (dust, color, sparks) = match self.material {
            Material::Timber => (vec3(0.55, 0.379, 0.217), vec3(0.42, 0.191, 0.067), 0),
            Material::Brick => (vec3(0.46, 0.238, 0.154), vec3(0.258, 0.065, 0.028), 2),
            Material::Stone => (vec3(0.356, 0.339, 0.314), vec3(0.195, 0.179, 0.163), 4),
            Material::Soil => (vec3(0.232, 0.161, 0.084), vec3(0.094, 0.061, 0.033), 0),
            Material::Metal => (vec3(0.24, 0.231, 0.222), vec3(0.115, 0.128, 0.146), 9),
            Material::Armor => (vec3(0.21, 0.22, 0.25), vec3(0.18, 0.22, 0.235), 15),
            Material::Shield => (vec3(0.24, 0.39, 0.5), vec3(0.29, 0.38, 0.41), 12),
            Material::Canvas => (vec3(0.56, 0.435, 0.27), vec3(0.32, 0.24, 0.08), 2),
            Material::Cloth => (vec3(0.21, 0.18, 0.14), Vec3::ZERO, 0),
        };
        let shield = self.material == Material::Shield;
        let metal = matches!(
            self.material,
            Material::Metal | Material::Armor | Material::Shield
        );
        if sparks > 0 && t < 0.39 {
            let hot = if shield {
                vec3(0.65, 3.6, 7.2)
            } else {
                vec3(7.4, 3.27, 0.91)
            };
            let fade = (1. - t / 0.094).max(0.).powi(2);
            if fade > 0. {
                let radius = size * (0.12 + 0.31 * fade);
                quad(
                    out,
                    p,
                    right * radius,
                    up * radius,
                    hot.extend(fade).to_array(),
                    20,
                );
                out.lights[0].include(
                    out.eye,
                    p + n * 0.16,
                    size * if metal { 3.6 } else { 1.4 },
                    hot * (fade * size),
                );
            }
            let drag = (-3.3 * t).exp();
            for i in 0..quality * sparks {
                let a = seed + i as f32 * 2.39996;
                let spread = 0.5 + 0.5 * (a * 5.31).cos();
                let lifetime = (0.09 + spread * 0.29) * if metal { 1. } else { 0.54 };
                if t >= lifetime {
                    continue;
                }
                let phase = t / lifetime;
                let lateral = side * a.cos() + along * a.sin();
                let lift = if shield {
                    0.74
                } else {
                    1.84 + 2.41 * (a * 2.6).sin().abs()
                };
                let velocity = (lateral * (3.4 + 4.8 * spread) + n * lift + slide * 6.3) * size;
                let offset = velocity * ((1. - drag) / 3.3) - Vec3::Y * (4.905 * t * t);
                if offset.dot(n) < 0. {
                    continue;
                }
                let tail = (velocity * drag - Vec3::Y * (9.81 * t)) * (0.014 * (1. - phase));
                let width = eye.cross(tail).normalize_or(right) * size * 0.019;
                let tint = hot
                    * if shield {
                        Vec3::ONE
                    } else {
                        vec3(1., 1. - phase * 0.81, 1. - phase)
                    };
                quad(
                    out,
                    p + offset,
                    tail,
                    width,
                    tint.extend(1. - phase).to_array(),
                    20,
                );
            }
        }

        let life = 1. - t / DURATION;
        let soft = matches!(self.material, Material::Cloth | Material::Canvas);
        let alpha = if metal || soft { 0.15 } else { 0.48 };
        for i in 0..quality * 3 {
            let a = seed + i as f32 * 2.39;
            let radius = (0.086 + 0.73 * t) * size * (1. + 0.31 * a.cos());
            let velocity = n * (0.57 + 0.22 * a.sin())
                + side * a.sin() * 0.67
                + along * a.cos() * 0.67
                + slide * 0.7
                + Vec3::Y * 0.43;
            let center = p + velocity * size * t + vec3(0.72, 0.22, 0.25) * t * t;
            quad(
                out,
                center,
                right * radius,
                up * radius * 0.91,
                dust.extend(alpha * life * life).to_array(),
                40,
            );
        }
        if soft || shield {
            return;
        }
        for i in 0..quality * if metal { 2 } else { 6 } {
            let a = seed + 2.39 * i as f32;
            let speed = 1.5 + 0.94 * (1.724 * a).sin();
            let vel = n * (1.62 + 0.89 * (3.1 * a).cos())
                + (side * a.cos() + along * a.sin()) * speed
                + slide * 3.1
                + Vec3::Y * 0.75;
            let center = p + vel * (size.sqrt() * t) - Vec3::Y * (4.905 * t * t);
            if (center - self.end).dot(n) < 0. {
                continue;
            }
            let spin = Quat::from_rotation_y(a + t * 17.) * Quat::from_rotation_z(a * 2. - t * 12.);
            let half = match self.material {
                Material::Timber => vec3(0.118, 0.012, 0.018),
                Material::Metal | Material::Armor => vec3(0.044, 0.009, 0.018),
                _ => vec3(0.048, 0.024, 0.033),
            };
            let scale = size * (0.71 + 0.31 * (2.57 * a).cos()) * (life * 3.1).min(1.);
            let tint = color * (1.14 + 0.6 * (a * 1.61).sin());
            spall(out, center, spin, half * scale, tint, a);
        }
    }
}

/// An uneven fracture around a four-sided ridge. Both ends taper, so the
/// same six points can form a long wood splinter or a short flake of stone.
fn spall(out: &mut DynamicMeshes, center: Vec3, spin: Quat, half: Vec3, tint: Vec3, seed: f32) {
    let skew = 0.34 * seed.sin();
    let vertices = [
        vec3(1., 0.15, -0.13),
        vec3(-1., -0.12, 0.18),
        vec3(skew, 1., 0.24),
        vec3(-0.25, 0.12, 1.),
        vec3(-skew, -0.76, -0.16),
        vec3(0.28, -0.21, -0.81),
    ]
    .map(|v| spin * (v * half));
    for [a, b] in [[2, 3], [3, 4], [4, 5], [5, 2]] {
        for face in [[0, a, b], [1, b, a]] {
            let [p, q, r] = face.map(|i| vertices[i]);
            let normal = (q - p).cross(r - p).normalize_or(Vec3::Y).to_array();
            let first = out.outlined_verts.len() as u32;
            for offset in [p, q, r] {
                out.outlined_verts.push(SceneVertex {
                    position: (center + offset).to_array(),
                    normal,
                    outline_normal: normal,
                    color: tint.extend(1.).to_array(),
                    uv: [0.; 2],
                    material_id: 0,
                });
            }
            out.outlined_indices
                .extend_from_slice(&[first, first + 1, first + 2]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::showcase::Shot;
    use orbital_rebellion_engine::{
        CombatEvent, FIXED_DT, HeadlessSimulation, PilotTuning, WeaponKind,
    };

    fn scene(name: &str) -> SectorScene {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../assets/scenes/{name}.glb"));
        SectorScene::load_glb(path).unwrap()
    }

    #[test]
    fn tapered_fragments_face_outwards_for_both_grain_directions() {
        let mut out = DynamicMeshes::default();
        for seed in [-1.57, 0., 1.57] {
            spall(
                &mut out,
                Vec3::ZERO,
                Quat::from_rotation_z(seed),
                vec3(0.1, 0.01, 0.02),
                Vec3::ONE,
                seed,
            );
        }
        assert_eq!(out.outlined_indices.len(), 3 * 8 * 3);
        for vertex in out.outlined_verts {
            let normal = Vec3::from_array(vertex.normal);
            assert!(normal.is_normalized() && normal.dot(Vec3::from_array(vertex.position)) > 0.);
        }
    }

    #[test]
    fn first_person_bursts_hit_the_crate_then_stone_despite_muzzle_parallax() {
        let scene = scene("colonial_courtyard");
        let tuning = PilotTuning::load_ron(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/tuning/pilot.ron"),
        )
        .unwrap();
        let mut sim = HeadlessSimulation::new(&scene, tuning);
        let mut out = DynamicMeshes::for_scene(&scene);
        let shot = Shot::Volley;
        shot.prepare(&mut sim);
        let mut contacts = Vec::new();
        out.delta = FIXED_DT;
        for frame in 0..164 {
            let f = frame as f32;
            if shot.tick(f + 1.).floor() == shot.tick(f).floor() {
                continue;
            }
            sim.step(shot.input(frame), FIXED_DT);
            out.eye = sim.snapshot().eye_position;
            out.clear();
            for ev in sim.drain_events() {
                if let CombatEvent::WeaponFired {
                    origin,
                    muzzle,
                    end,
                    contact,
                    ..
                } = ev
                {
                    assert_ne!(origin, muzzle);
                    let hit = contact.expect("a confirmed solid contact");
                    out.impacts.record(hit, origin, muzzle, end, false);
                    let burst = out.impacts.bursts.last().unwrap();
                    contacts.push(burst.material);
                    assert!(burst.normal.dot(end - origin) < 0.);
                    assert!(sim.active_tracers().iter().any(|t| burst.matches(t)));
                }
            }
            advance(&mut out, sim.active_tracers(), 2, 0.);
            append_marks(&mut out, sim.broken_cover());
        }
        assert_eq!(
            contacts,
            [
                Material::Timber,
                Material::Timber,
                Material::Timber,
                Material::Stone,
                Material::Stone,
                Material::Stone
            ]
        );
        assert_eq!(out.impacts.bursts.len(), contacts.len());
        assert!(out.particle_verts.iter().any(|v| v.material_id == 51));
        assert!(sim.broken_cover().is_empty());
    }

    #[test]
    fn frame_contacts_need_a_tracer_and_leave_no_marks_on_a_breached_wall() {
        for (name, part, kind) in [
            ("colonial_courtyard", "BreachHouseFront", Material::Timber),
            ("concord_valley", "FoundryNorthBay2", Material::Brick),
            ("concord_valley", "BridgeWallSouth1", Material::Timber),
            ("colonial_courtyard", "CourtyardFloor", Material::Stone),
        ] {
            let scene = scene(name);
            let mut out = DynamicMeshes::for_scene(&scene);
            let collider = scene.colliders.iter().position(|c| c.name == part).unwrap();
            let ColliderSpec::Cuboid {
                center,
                rotation,
                half_extents,
            } = scene.colliders[collider].spec
            else {
                panic!()
            };
            let axis = if kind == Material::Stone {
                Vec3::Y
            } else {
                Vec3::Z
            };
            let normal = rotation * axis;
            let end = center + rotation * (axis * half_extents);
            let start = end + normal * 4.;
            let shot = ShotContact::Scenery { collider, normal };
            let tracer = TracerSnapshot {
                start,
                end,
                age: 0.033,
                lifetime: 0.14,
                hit_target: false,
                weapon: WeaponKind::PilotRailMusket,
            };
            out.eye = start;
            out.impacts.record(shot, start, start, end, true);
            assert_eq!(out.impacts.bursts[0].material, kind);
            advance(&mut out, &[], 2, 0.);
            assert!(out.impacts.bursts.is_empty());
            out.impacts.record(shot, start, start, end, true);
            advance(&mut out, &[tracer], 0, 0.);
            assert!(out.particle_verts.is_empty() && out.outlined_verts.is_empty());
            advance(&mut out, &[tracer], 1, 0.);
            assert!(!out.particle_verts.is_empty() && !out.outlined_verts.is_empty());
            out.clear();
            append_marks(&mut out, &[]);
            assert_eq!(out.particle_verts.len(), 4);
            out.clear();
            let broken = BrokenCover {
                name: part.to_owned(),
                center,
                half_extents,
                rotation,
                impact: end,
                direction: -normal,
                age: 0.1,
            };
            append_marks(&mut out, &[broken]);
            assert!(out.particle_verts.is_empty());
            out.delta = MARK_LIFE + 0.1;
            advance(&mut out, &[], 2, 0.);
            assert!(out.impacts.bursts.is_empty() && out.particle_verts.is_empty());
        }
    }

    #[test]
    fn armor_and_shields_use_distinct_bursts_and_a_fixed_history() {
        let mut out = DynamicMeshes::default();
        let end = Vec3::NEG_Z * 4.;
        let tracer = TracerSnapshot {
            start: Vec3::ZERO,
            end,
            age: 0.02,
            lifetime: 0.14,
            hit_target: true,
            weapon: WeaponKind::PilotRailMusket,
        };
        for (contact, blue) in [(ShotContact::Armor, false), (ShotContact::Shield, true)] {
            out.clear();
            out.clear_contacts();
            out.impacts
                .record(contact, Vec3::ZERO, Vec3::ZERO, end, true);
            advance(&mut out, &[tracer], 2, 0.);
            let color = out.particle_verts[0].color;
            assert_eq!(color[0] < color[2], blue);
            assert_eq!(out.outlined_verts.is_empty(), blue);
            assert!(!out.particle_verts.iter().any(|v| v.material_id == 51));
        }
        for i in 1..=CAPACITY * 2 {
            out.impacts.record(
                ShotContact::Dummy,
                Vec3::ZERO,
                Vec3::ZERO,
                end * i as f32,
                false,
            );
        }
        assert_eq!(out.impacts.bursts.len(), CAPACITY);
        assert_eq!(out.impacts.bursts[0].end, end * (CAPACITY + 1) as f32);
    }
}
