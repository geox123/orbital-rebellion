//! Articulated meshes in the same socket coordinates as the physics rig.
mod proportions;
mod wear;

use orbital_rebellion_engine::FrameModelKind;
use std::sync::OnceLock;

static AVAILABLE: OnceLock<[bool; 8]> = OnceLock::new();
pub(crate) type LegPivots = [[Vec3; 3]; 2];
static LEGS: [OnceLock<LegPivots>; 8] = [const { OnceLock::new() }; 8];

pub(crate) fn leg_pivots(kind: FrameModelKind) -> Option<LegPivots> {
    LEGS.get(kind as usize)?.get().copied()
}

pub fn available(kind: FrameModelKind) -> bool {
    AVAILABLE
        .get()
        .and_then(|m| m.get(kind as usize))
        .copied()
        .unwrap_or(false)
}

pub(crate) fn shoulder_lift(kind: FrameModelKind) -> Vec3 {
    if kind.faction() == orbital_rebellion_engine::Faction::OrbitalCrown {
        Vec3::Y * 0.32
    } else {
        Vec3::ZERO
    }
}

/// Raise both articulated chains to meet the higher Gen-IV shoulder line.
/// Collision and targeting keep the simulation's original socket origins.
pub fn align(frame: &mut orbital_rebellion_engine::FrameCombatSnapshot) {
    if available(frame.kind)
        && frame.kind.faction() == orbital_rebellion_engine::Faction::OrbitalCrown
    {
        let delta = frame.tilt_rotation() * shoulder_lift(frame.kind);
        for arm in [&mut frame.left_arm_pose, &mut frame.right_arm_pose] {
            arm.shoulder += delta;
            arm.elbow += delta;
            arm.wrist += delta;
        }
    }
}

use crate::{
    combat_visuals::viewmodel::Part,
    rig::{Skin, decode},
};
use glam::{Quat, Vec3, vec3};
use orbital_rebellion_engine::{FramePartKind as Socket, FrameRigDimensions, SceneVertex};
use std::path::Path;

const FILES: [&str; 8] = [
    "gen2_minuteman",
    "gen2_ranger",
    "gen2_ironwall",
    "gen2_longhunter",
    "gen4_vanguard",
    "gen4_spectre",
    "gen4_aegis",
    "gen4_arbalest",
];

pub struct Body {
    pub id: usize,
    pub parts: [Part; 8],
    pub atlas: image::RgbaImage,
}

pub fn load(root: &Path) -> Result<Vec<Body>, String> {
    let mut bodies = Vec::new();
    let mut loaded = [false; 8];
    for (id, stem) in FILES.iter().enumerate() {
        let path = root.join(format!("{stem}.glb"));
        if !path.is_file() {
            continue;
        }
        let (mut skin, atlas) = decode(&path).map_err(|e| format!("{stem}: {e}"))?;
        proportions::fit(&mut skin, FrameModelKind::ROSTER_ALL[id]);
        let parts = split(&skin, id);
        crate::mantle::fit(
            FrameModelKind::ROSTER_ALL[id],
            &parts[Socket::LeftPauldron as usize],
            &parts[Socket::TorsoAndLegs as usize],
        );
        bodies.push(Body { id, parts, atlas });
        loaded[id] = true;
    }
    AVAILABLE.get_or_init(|| loaded);
    Ok(bodies)
}

// Dimensions in metres on the fitted skin. Follow the V of each visor
// and normalize each visible Lantern Core to its own lens radius. Only
// Vanguard has the circular front optic among the four Gen-IV models.
fn optic(kind: FrameModelKind, p: Vec3, head: bool, chest: bool) -> [f32; 3] {
    use FrameModelKind::*;
    let (sill, pitch, center, radius) = match kind {
        Minuteman => (6.410, 0.25, 5.365, 0.129),
        RangerCourier => (6.469, 0.27, 5.451, 0.146),
        IronwallSapper => (6.435, 0.25, 5.365, 0.177),
        LonghunterRifleman => (6.397, 0.18, 5.272, 0.196),
        Vanguard => (6.378, 0.48, 5.326, 0.176),
        Spectre => (6.308, 0.46, 0., 0.),
        Aegis => (6.395, 0.46, 0., 0.),
        Arbalest => (6.343, 0.66, 0., 0.),
        Prototype => return [0.; 3],
    };
    if head {
        [p.x, p.y - sill - p.x.abs() * pitch, 1.]
    } else if chest && radius > 0. {
        [(p.x - 0.005) / radius, (p.y - center) / radius, -1.]
    } else {
        [0.; 3]
    }
}

// One rigid socket per triangle keeps machined panels from stretching when
// a joint moves or is severed. Translate into the shared graft coordinate
// system here, once, so playback uses the same transforms as the older rig.
fn split(skin: &Skin, id: usize) -> [Part; 8] {
    use Socket::*;
    let kind = FrameModelKind::ROSTER_ALL[id];
    let dims = FrameRigDimensions::for_kind(kind);
    let b = &skin.bind;
    let pelvis = (b[18] + b[23]) * 0.5;
    let offset = vec3(-pelvis.x, 0., 0.12 - pelvis.z);
    LEGS[id]
        .get_or_init(|| [18, 23].map(|i| [b[i], b[i + 1], b[i + 2]].map(|joint| joint + offset)));
    let mut parts: [Part; 8] = Default::default();
    let mut lookup = vec![[u32::MAX; 8]; skin.vertices.len()];
    let bend = wear::curvature(skin);
    for tri in skin.indices.as_chunks::<3>().0 {
        // Some automatic skins bridge distant UV islands with long slivers
        // from a wrist to an ankle. No intact panel spans this distance.
        let [a, b0, c] = [tri[0], tri[1], tri[2]].map(|i| skin.vertices[i as usize].position);
        if a.distance_squared(b0)
            .max(b0.distance_squared(c))
            .max(c.distance_squared(a))
            > 1.5 * 1.5
        {
            continue;
        }
        let p = (a + b0 + c) / 3.;
        let left = p.x < 0.;
        let (arm, clavicle, upper, fore, base, shoulder, elbow, wrist) = if left {
            (
                9,
                LeftPauldron,
                LeftUpperArm,
                LeftForearm,
                dims.left_pauldron,
                dims.left_shoulder,
                dims.left_elbow,
                dims.left_wrist,
            )
        } else {
            (
                14,
                RightPauldron,
                RightUpperArm,
                RightForearm,
                dims.right_pauldron,
                dims.right_shoulder,
                dims.right_elbow,
                dims.right_wrist,
            )
        };
        let mut votes = [0.; 8];
        for &i in tri {
            let v = &skin.vertices[i as usize];
            for (j, w) in v.joints.into_iter().zip(v.weights) {
                let slot = match j {
                    5..=7 => Head,
                    8 | 13 => clavicle,
                    9 | 14 => upper,
                    10..=12 | 15..=17 => fore,
                    _ => TorsoAndLegs,
                };
                votes[slot as usize] += w;
            }
        }
        let mut slot = Socket::ALL
            .into_iter()
            .max_by(|a, b| votes[*a as usize].total_cmp(&votes[*b as usize]))
            .unwrap();
        // The skin weights cross seams between the shoulder and stationary
        // equipment. Cut in fitted body coordinates, including the long
        // Spectre pack which has an offset of over a metre in the source.
        let q = p + offset;
        let fixed_pack = match kind {
            FrameModelKind::Spectre => q.z > 0.85,
            FrameModelKind::RangerCourier => q.z > 0.65,
            FrameModelKind::LonghunterRifleman => q.z > 0.54 && q.x.abs() < 0.77,
            FrameModelKind::Arbalest => q.x < -0.48 && (q.y > 6.27 || (q.y > 5.52 && q.z > 0.54)),
            FrameModelKind::Aegis => q.z > 0.75 && q.x.abs() < 0.76,
            _ => false,
        };
        let axis = (b[arm + 2] - b[arm + 1]).normalize();
        if !fixed_pack && p.y > 4. && (p - b[arm + 2]).dot(axis) > 0.005 {
            continue;
        }
        if p.y > b[5].y - 0.06 && p.x.abs() < 0.51 && p.z < 0.50 {
            slot = Head;
        }
        if slot == upper && p.x.abs() < b[arm].x.abs() + 0.40 && p.y > b[arm].y - 0.07 {
            slot = clavicle;
        }
        if slot == clavicle && p.x.abs() < 0.63 {
            slot = TorsoAndLegs;
        }
        if fixed_pack {
            slot = TorsoAndLegs;
        }
        let mut origin = Vec3::ZERO;
        let mut rot = Quat::IDENTITY;
        let mut shift = offset;
        let mut axial = Vec3::ZERO;
        let mut stretch = 0.;
        if slot == upper || slot == fore {
            let j = if slot == upper { arm } else { arm + 1 };
            let dest = if slot == upper {
                elbow - shoulder
            } else {
                wrist - elbow
            };
            let src = b[j + 1] - b[j];
            axial = src.normalize();
            rot = Quat::from_rotation_arc(axial, dest.normalize());
            stretch = dest.length() / src.length() - 1.;
            origin = b[j];
            shift = Vec3::ZERO;
        } else if slot == Head {
            shift -= dims.neck;
        } else if slot == clavicle {
            shift -= base;
        }
        let k = slot as usize;
        let part = &mut parts[k];
        for &raw in tri {
            let i = raw as usize;
            let index = &mut lookup[i][k];
            if *index == u32::MAX {
                let v = &skin.vertices[i];
                let delta = v.position - origin;
                let mut position = rot * (delta + axial * delta.dot(axial) * stretch) + shift;
                // Seat the imported shell beneath the new rotating cap. Its
                // upper-arm triangles also need clearance through a full lift.
                let radius = match kind.role() {
                    orbital_rebellion_engine::FrameRole::Breacher => 0.37,
                    orbital_rebellion_engine::FrameRole::Recon => 0.245,
                    _ => 0.30,
                };
                if slot == clavicle {
                    let pivot = shoulder - base + shoulder_lift(kind);
                    let d = position - pivot;
                    let safe = d.clamp_length_max(radius * 1.16);
                    let keep = ((0.85 - (position.x + base.x).abs()) / 0.23).clamp(0., 1.);
                    position = pivot + safe.lerp(d, keep);
                } else if slot == upper {
                    let link = elbow - shoulder;
                    let u = position.dot(link) / link.length_squared();
                    let radial = position - link * u;
                    let keep = ((u - 0.46) / 0.4).clamp(0., 1.);
                    position = link * u + radial.clamp_length_max(radius).lerp(radial, keep);
                }
                if slot == fore {
                    // The triangle cut can leave points hanging past the
                    // sleeve. Tuck the lip into the round wrist coupler
                    // once in bind space, before the arm starts moving.
                    let lower = wrist - elbow;
                    let axis = lower.normalize();
                    let end = position - lower;
                    let along = end.dot(axis);
                    if along > -0.21 {
                        let radial = end - axis * along;
                        let inset = ((along + 0.21) / 0.13).clamp(0., 1.);
                        let rim = radial.lerp(radial.clamp_length_max(0.195), inset);
                        position = lower + axis * along.min(-0.036) + rim;
                    }
                }
                // Transform the surface normal by the inverse axial scale.
                let n = v.normal + axial * v.normal.dot(axial) * ((1. + stretch).recip() - 1.);
                let normal = (rot * n).normalize_or(Vec3::Y).to_array();
                *index = part.vertices.len() as u32;
                // Masks for lamps stay attached to their own armor pieces.
                let face = slot == Head && v.position.z < b[5].z - 0.12;
                let chest = slot == TorsoAndLegs
                    && v.position.z < -0.20
                    && v.position.x.abs() < 0.42
                    && v.position.y > 4.2;
                let [u, v_lens, tag] = optic(kind, v.position, face, chest);
                // Location 3 is otherwise unused on these materials. Supply
                // the actual Mixamo thigh, shin and foot weights to both
                // surface passes. Keep the toe armor rigid with the foot.
                let mut legs = [0_f32; 3];
                for (joint, w) in v.joints.into_iter().zip(v.weights) {
                    match joint {
                        18 | 23 => legs[0] += w,
                        19 | 24 => legs[1] += w,
                        20..=22 | 25..=27 => legs[2] += w,
                        _ => {}
                    }
                }
                // Sharpen the blend so plates pivot without bending rubberily.
                let rest = (1. - legs.iter().sum::<f32>()).max(0.);
                let norm = rest * rest + legs.iter().map(|w| w * w).sum::<f32>();
                let weights = legs.map(|w| w * w / norm);
                part.vertices.push(SceneVertex {
                    position: position.to_array(),
                    normal,
                    outline_normal: weights,
                    color: [u, v_lens, tag, bend[i]],
                    uv: v.uv,
                    material_id: 30 + id as u32,
                });
            }
            part.indices.push(*index);
        }
    }
    // Replace the open sections at each cut with nested steel bearings.
    for (upper, fore, axis, sign) in [
        (
            LeftUpperArm,
            LeftForearm,
            dims.left_elbow - dims.left_shoulder,
            -1.,
        ),
        (
            RightUpperArm,
            RightForearm,
            dims.right_elbow - dims.right_shoulder,
            1.,
        ),
    ] {
        use crate::combat_visuals::viewmodel::{BRASS, INK, STEEL};
        let mut seal = Part::default();
        let s = if id % 4 == 1 {
            0.82
        } else if id % 4 == 2 {
            1.14
        } else {
            1.
        };
        let ax = axis.normalize();
        let mut collar = |base: Vec3, w: f32, r: f32| {
            seal.rod(base - ax * w, base + ax * w, r * 0.86, INK);
            for (i, col) in [STEEL, INK, STEEL, INK, STEEL].into_iter().enumerate() {
                let center = base + ax * (i as f32 - 2.) * w * 0.33;
                seal.rod(
                    center - ax * w * 0.16,
                    center + ax * w * 0.16,
                    r * if i % 2 == 0 { 1. } else { 0.96 },
                    col,
                );
            }
        };
        collar(ax * 0.13, 0.30, 0.30 * s);
        collar(axis - ax * 0.07, 0.17, 0.213 * s);
        let axis_out = Vec3::Z * sign;
        let pin = axis + axis_out * 0.212 * s;
        seal.rod(axis - axis_out * 0.207 * s, pin, 0.225 * s, INK);
        seal.rod(pin, pin + axis_out * 0.024, 0.19 * s, STEEL);
        seal.rod(
            pin + axis_out * 0.024,
            pin + axis_out * 0.044,
            0.124 * s,
            if id >= 4 { BRASS } else { INK },
        );
        let target = &mut parts[upper as usize];
        seal.finish(false).place_on_buffers(
            &mut target.vertices,
            &mut target.indices,
            Vec3::ZERO,
            Quat::IDENTITY,
            1.,
        );
        let mut bearing = Part::default();
        bearing.taper(-ax * 0.08, ax * 0.22, 0.17 * s, 0.217 * s, STEEL);
        let target = &mut parts[fore as usize];
        bearing.finish(false).place_on_buffers(
            &mut target.vertices,
            &mut target.indices,
            Vec3::ZERO,
            Quat::IDENTITY,
            1.,
        );
    }
    for (slot, left) in [(LeftPauldron, true), (RightPauldron, false)] {
        crate::frame_visuals::mount_shoulder(kind, left, &mut parts[slot as usize]);
    }
    crate::motion::fit_soles(
        FrameModelKind::ROSTER_ALL[id],
        &parts[TorsoAndLegs as usize].vertices,
    );
    parts
}

#[test]
fn all_eight_frames_have_finite_socket_geometry_and_seven_metre_rest_poses() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models");
    for (id, name) in FILES.iter().enumerate() {
        let (mut skin, _) = decode(&root.join(format!("{name}.glb"))).unwrap();
        let kind = FrameModelKind::ROSTER_ALL[id];
        let source = skin.bind;
        proportions::fit(&mut skin, kind);
        let width = skin.bind[25].x - skin.bind[20].x;
        if kind == FrameModelKind::Spectre {
            assert!((width - 1.68).abs() < 0.005);
            assert!(skin.bind[18].distance(skin.bind[23]) > 1.15);
            assert!(width > skin.bind[18].distance(skin.bind[23]));
        } else {
            assert!((1.89..2.26).contains(&width), "{name} stance {width}");
        }
        for leg in [18, 23] {
            let [hip, knee, ankle] = [leg, leg + 1, leg + 2].map(|j| skin.bind[j].y);
            assert!((3.84..4.09).contains(&hip), "{name} hip {hip}");
            assert!((2.48..2.66).contains(&knee), "{name} knee {knee}");
            assert!((0.7..0.87).contains(&ankle), "{name} ankle {ankle}");
            assert!(knee > source[leg + 1].y);
        }
        for v in &skin.vertices {
            assert!(v.normal.is_finite() && v.position.is_finite());
            assert!(v.position.y > -0.01 && v.position.y < 7.01);
        }
        let max_y = skin
            .vertices
            .iter()
            .map(|v| v.position.y)
            .fold(0.0_f32, f32::max);
        assert!((max_y - 7.).abs() < 0.01, "{name} height {max_y}");
        let parts = split(&skin, id);
        let head = &parts[Socket::Head as usize];
        let chest = &parts[Socket::TorsoAndLegs as usize];
        assert!(
            head.vertices.iter().any(|v| {
                v.color[2] == 1. && v.color[0].abs() < 0.23 && v.color[1].abs() < 0.08
            }),
            "{name} has no visor"
        );
        let visible_lens = chest
            .vertices
            .iter()
            .any(|v| v.color[2] == -1. && v.color[0].hypot(v.color[1]) < 1.3);
        assert_eq!(visible_lens, id <= 4, "{name} lens");
        for (i, part) in parts.into_iter().enumerate() {
            assert!(!part.indices.is_empty(), "{name} / {i}");
            for v in &part.vertices {
                assert!(v.color.iter().all(|a| a.is_finite()));
                assert!((0.0..=1.0).contains(&v.color[3]));
            }
            for tri in part.indices.as_chunks::<3>().0 {
                let [a, b, c] = [tri[0], tri[1], tri[2]]
                    .map(|j| Vec3::from_array(part.vertices[j as usize].position));
                assert!(a.is_finite() && b.is_finite() && c.is_finite());
                assert!(
                    a.distance(b).max(b.distance(c)).max(c.distance(a)) < 1.9,
                    "{name} / {i}"
                );
            }
        }
    }
}
