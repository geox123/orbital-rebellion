//! Close-range faction uniforms. The gun sockets, stride and gaze come from the
//! same live pose as the cheaper segmented models used at a distance.
use super::{Feet, Rig, SceneVertex, joint};
use glam::{Affine3A, Quat, Vec3, vec3};
use std::{path::Path, sync::OnceLock};

use crate::rig::{Skin, decode};
static SKIN: [OnceLock<Skin>; 2] = [const { OnceLock::new() }; 2];

pub(crate) fn load(path: &Path, crown: bool) -> Result<image::RgbaImage, String> {
    let (skin, image) = decode(path).map_err(|e| format!("{}: {e}", path.display()))?;
    SKIN[crown as usize].get_or_init(|| skin);
    Ok(image)
}

fn anchor(source: Vec3, dest: Vec3, q: Quat) -> Affine3A {
    Affine3A::from_rotation_translation(q, dest - q * source)
}

// Stretch only along the bone axis to meet a socket. This compensates
// for proportions differing slightly between the two levels of detail.
fn segment(a: Vec3, b: Vec3, x: Vec3, y: Vec3) -> Affine3A {
    let axis = (b - a).normalize();
    let offset = y - x;
    let q = Quat::from_rotation_arc(axis, offset.normalize_or(axis));
    let stretch = offset.length() / (b - a).length() - 1.;
    let basis = |v: Vec3| q * (v + axis * (v.dot(axis) * stretch));
    let m = glam::Mat3::from_cols(basis(Vec3::X), basis(Vec3::Y), basis(Vec3::Z));
    Affine3A::from_mat3_translation(m, x - m * a)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn append(
    rig: &mut Rig<'_>,
    crown: bool,
    hips: Vec3,
    belt: Quat,
    torso: Quat,
    head: Quat,
    stock: Vec3,
    aim: Quat,
    feet: Feet,
) -> bool {
    let Some(skin) = SKIN[crown as usize].get() else {
        return false;
    };
    let b = &skin.bind;
    let root = (b[18] + b[23]) * 0.5;
    let origin = hips * 0.01 + Vec3::Y * 0.018;
    let body = anchor(root, origin, torso);
    let mut pose = [body; 28];
    pose[0] = anchor(root, origin, belt);
    pose[5..8].fill(anchor(b[5], body.transform_point3(b[5]), head));
    for (sign, arm, leg, grip) in [
        (-1., 9, 18, vec3(-4.9, -6.8, -47.4)),
        (1., 14, 23, vec3(3.9, -7., -20.)),
    ] {
        let shoulder = body.transform_point3(b[arm]);
        let wrist = (stock + aim * grip) * 0.01;
        let elbow = joint(shoulder, wrist, vec3(sign * 0.68, -1., 0.17), 0.285, 0.26);
        pose[arm] = segment(b[arm], b[arm + 1], shoulder, elbow);
        pose[arm + 1] = segment(b[arm + 1], b[arm + 2], elbow, wrist);
        // The weapon includes closed gloves. Tuck open fingers into them.
        let hand = aim * Quat::from_rotation_arc(Vec3::X * sign, Vec3::NEG_Z);
        let glove = Affine3A::from_scale_rotation_translation(
            Vec3::splat(0.37),
            hand,
            wrist - hand * b[arm + 2] * 0.37,
        );
        pose[arm + 2..arm + 4].fill(glove);

        let (ankle, foot) = feet[usize::from(sign < 0.)];
        let ankle = ankle * 0.01 + vec3(0., 0.056, 0.) + foot * vec3(0., 0., 0.035);
        let hip = pose[0].transform_point3(b[leg]);
        let knee = joint(hip, ankle, vec3(sign * 0.10, 0., -1.), 0.40, 0.41);
        pose[leg] = segment(b[leg], b[leg + 1], hip, knee);
        pose[leg + 1] = segment(b[leg + 1], b[leg + 2], knee, ankle);
        pose[leg + 2..leg + 5].fill(anchor(
            b[leg + 2],
            ankle,
            foot * Quat::from_rotation_y(sign * 0.22),
        ));
    }
    let world = Affine3A::from_rotation_translation(rig.facing, rig.origin);
    let palette = pose.map(|p| world * p);
    let normals = palette.map(|p| p.matrix3.inverse().transpose());
    let start = rig.out.outlined_verts.len() as u32;
    rig.out.outlined_verts.extend(skin.vertices.iter().map(|v| {
        let mut p = Vec3::ZERO;
        let mut n = Vec3::ZERO;
        for (j, w) in v.joints.into_iter().zip(v.weights) {
            if w > 0. {
                p += palette[j as usize].transform_point3(v.position) * w;
                n += (normals[j as usize] * v.normal) * w;
            }
        }
        let normal = n.normalize_or(Vec3::Y).to_array();
        SceneVertex {
            position: p.to_array(),
            normal,
            outline_normal: normal,
            color: [1.; 4],
            uv: v.uv,
            material_id: 26 + u32::from(crown),
        }
    }));
    rig.out
        .outlined_indices
        .extend(skin.indices.iter().map(|i| i + start));
    true
}

#[test]
fn field_uniform_fits_the_skeleton() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/militia_field.glb");
    let (s, _) = decode(&path).unwrap();
    assert!(
        s.vertices
            .iter()
            .all(|v| (v.weights.iter().sum::<f32>() - 1.).abs() < 0.001)
    );
    assert!(s.bind.iter().all(|b| b.is_finite()));
    assert!(
        s.vertices
            .iter()
            .any(|v| (1.78..1.83).contains(&v.position.y))
    );
}
