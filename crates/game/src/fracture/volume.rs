//! Build closed sections from the clipped facade. Extrusion is toward the
//! interior, preserving the position of the painted face. The new side faces
//! and backs share the motion of that section all the way to the ground.
use super::{SceneVertex, Vec3};
use glam::Vec2;

/// Bit shared with the surface and reflection shaders. All detached geometry
/// uses its own texture coordinates and a dust-roughened light response.
pub(super) const DETACHED: u32 = 64;
pub(super) const MORTAR: u32 = 44;
const GRAIN: u32 = 45;
const SLATE: u32 = 46;

fn vertex(position: Vec3, n: Vec3, material: u32, color: Vec3, uv: Vec2) -> SceneVertex {
    SceneVertex {
        position: position.to_array(),
        normal: n.to_array(),
        outline_normal: n.to_array(),
        color: color.extend(1.).to_array(),
        uv: uv.to_array(),
        material_id: material,
    }
}

pub(super) fn plane_uv(p: Vec3, n: Vec3) -> Vec2 {
    let u = if n.y.abs() > 0.71 {
        Vec3::X
    } else if n.x.abs() > n.z.abs() {
        -Vec3::Z * n.x.signum()
    } else {
        Vec3::X * n.z.signum()
    };
    Vec2::new(p.dot(u), -p.dot(n.cross(u).normalize_or(Vec3::Y)))
}

fn profile(mat: u32, mill: bool, n: Vec3, area: f32) -> Option<(f32, u32, Vec3)> {
    let end = Vec3::new(0.34, 0.178, 0.084);
    let broad = area > 0.017;
    match mat {
        // Brick courses, inner mortar and solid stone.
        1 if broad => Some((
            if mill { 0.49 } else { 0.19 },
            MORTAR,
            Vec3::new(0.27, 0.113, 0.062),
        )),
        4 if broad => Some((0.108, 4, Vec3::new(0.28, 0.25, 0.225))),
        // Slate bed and rafters. The side shader separates the three layers.
        5 if broad => Some((if n.y.abs() > 0.45 { 0.265 } else { 0.107 }, SLATE, end)),
        22 if broad => Some((0.16, GRAIN, end)),
        3 if broad => Some((if area > 0.11 { 0.222 } else { 0.087 }, GRAIN, end)),
        23 if area > 0.02 => Some((0.037, 24, Vec3::new(0.097, 0.131, 0.135))),
        _ => None,
    }
}

pub(super) fn close(faces: &mut Vec<SceneVertex>, mill: bool) {
    let initial = faces.len();
    for i in (0..initial).step_by(3) {
        let [a, b, c] = [faces[i], faces[i + 1], faces[i + 2]];
        let pts = [a, b, c].map(|v| Vec3::from(v.position));
        let edge = (pts[1] - pts[0]).cross(pts[2] - pts[0]);
        let area = edge.length() * 0.5;
        let n = edge.normalize_or(Vec3::Y);
        // Store the same projected metres as the static material. A moving
        // brick keeps its mortar lines when it spins through the air.
        for v in &mut faces[i..i + 3] {
            if matches!(a.material_id, 1..=7 | 22 | 24) {
                v.uv = plane_uv(Vec3::from(v.position), Vec3::from(v.normal)).to_array();
            }
            // A disconnected light or broken pane no longer has the bright
            // interior behind it. The reflection pass sees the same glass.
            if matches!(a.material_id, 8 | 14 | 23) {
                v.color = if a.material_id == 8 {
                    [0.208, 0.124, 0.054, 1.]
                } else {
                    [0.069, 0.092, 0.104, 1.]
                };
                v.material_id = 0;
            }
            v.material_id |= DETACHED;
        }
        let Some((depth, kind, color)) = profile(a.material_id, mill, n, area) else {
            continue;
        };
        let back = pts.map(|p| p - depth * n);
        for k in [2, 1, 0] {
            let p = back[k];
            faces.push(vertex(
                p,
                -n,
                DETACHED | if kind == SLATE { GRAIN } else { kind },
                color * 0.67,
                plane_uv(p, -n),
            ));
        }
        for k in 0..3 {
            let j = (k + 1) % 3;
            let along = pts[j] - pts[k];
            let side = along.cross(n).normalize_or(Vec3::X);
            let length = along.length();
            let points = [pts[k], back[k], back[j], pts[j]];
            for idx in [0, 1, 2, 0, 2, 3] {
                let p = points[idx];
                let uv = if kind == MORTAR {
                    plane_uv(p, side)
                } else {
                    Vec2::new(
                        if idx < 2 { 0. } else { length },
                        if idx == 1 || idx == 2 { depth } else { 0. },
                    )
                };
                faces.push(vertex(p, side, DETACHED | kind, color, uv));
            }
        }
    }
}

#[test]
fn broken_glass_loses_emission_and_all_cut_faces_use_local_shading() {
    for mat in [8, 14, 23, 1, 22, 24] {
        let mut v = [Vec3::ZERO, Vec3::Z, Vec3::X]
            .map(|p| vertex(p, Vec3::Y, mat, Vec3::splat(2.), Vec2::ZERO))
            .to_vec();
        close(&mut v, true);
        assert!(v.iter().all(|p| p.material_id & DETACHED != 0));
        if matches!(mat, 8 | 14 | 23) {
            assert!(v[..3].iter().all(|p| p.material_id == DETACHED));
            assert!(v.iter().all(|p| p.color[..3].iter().all(|c| *c < 0.3)));
        } else {
            assert_eq!(v[2].material_id, DETACHED | mat);
            assert_eq!(v[2].uv, [1., 0.]);
        }
    }
}

#[test]
fn cut_faces_have_backing_depth_caps_and_outward_winding() {
    for (mat, depth) in [(1, 0.49), (3, 0.222), (5, 0.265), (22, 0.16)] {
        let mut v = [Vec3::ZERO, Vec3::Z, Vec3::X]
            .map(|p| vertex(p, Vec3::Y, mat, Vec3::ONE, Vec2::ZERO))
            .to_vec();
        close(&mut v, true);
        assert_eq!(v.len(), 24);
        let centroid = Vec3::new(1. / 3., -depth / 2., 1. / 3.);
        for t in v.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|j| Vec3::from(t[j].position));
            let normal = Vec3::from(t[0].normal);
            assert!((b - a).cross(c - a).dot(normal) > 0.);
            assert!((a - centroid).dot(normal) > 0.);
        }
        assert!((v[3].position[1] + depth).abs() < 1e-5);
    }
}
