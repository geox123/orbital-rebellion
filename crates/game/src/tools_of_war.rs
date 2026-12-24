//! Each side tool has one mesh, one grip and a separate keeper. The keeper
//! stays on the pelvis through the entire draw, strike and return.

use glam::{Quat, Vec3, vec3};
use orbital_rebellion_engine::{FrameCombatSnapshot, FrameModelKind, SceneVertex};
use std::sync::OnceLock;

use crate::combat_visuals::{
    DynamicMeshes,
    viewmodel::{BLUED, BRASS, Color, INK, LEATHER, Part, STEEL, WALNUT},
};

const CERAMIC: Color = [0.71, 0.72, 0.69, 1.];
const EDGE: Color = [0.53, 0.59, 0.63, 1.];
const CRIMSON: Color = [0.49, 0.024, 0.017, 1.];
const RUST: Color = [0.243, 0.112, 0.044, 1.];
const INDICATOR: Color = [1.71, 0.65, 0.079, 1.];

fn saddle(crown: bool) -> Vec3 {
    vec3(if crown { 499. } else { -499. }, -160., -168.)
}

/// The cutting head is a sweep of rectangular cross sections. Separate
/// normals on every flat preserve the polished bevel against the dark steel.
fn head(part: &mut Part, stations: &[[f32; 4]], color: Color) {
    let section = |[x, bottom, top, w]: [f32; 4]| {
        [
            vec3(x, bottom, -w),
            vec3(x, top, -w),
            vec3(x, top, w),
            vec3(x, bottom, w),
        ]
    };
    let mut face = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| {
        let normal = (b - a).cross(c - a).normalize().to_array();
        let start = part.vertices.len() as u32;
        for p in [a, b, c, d] {
            part.vertices.push(SceneVertex {
                position: p.to_array(),
                normal,
                color,
                outline_normal: normal,
                uv: [0.; 2],
                material_id: 0,
            });
        }
        part.indices
            .extend([start, start + 1, start + 2, start, start + 2, start + 3]);
    };
    for pair in stations.windows(2) {
        let a = section(pair[0]);
        let b = section(pair[1]);
        for i in 0..4 {
            let j = (i + 1) % 4;
            face(a[i], a[j], b[j], b[i]);
        }
    }
    let [a, b, c, d] = section(stations[0]);
    face(d, c, b, a);
    let [a, b, c, d] = section(stations[stations.len() - 1]);
    face(a, b, c, d);
}

fn axe(part: &mut Part, crown: bool) {
    if crown {
        // A swept boarding axe with a ceramic cheek, an inset crimson boss,
        // a short piercing poll and a contrasting honed cutting edge.
        head(
            part,
            &[
                [-269., 116., 132., 6.],
                [-156., -53., 107., 57.],
                [-86., -88., 112., 83.],
                [92., -99., 108., 86.],
                [196., -141., 54., 67.],
                [268., -192., 76., 55.],
                [346., -270., 161., 38.],
            ],
            BLUED,
        );
        head(
            part,
            &[
                [345., -271., 161., 39.],
                [394., -259., 164., 22.],
                [439., -213., 122., 4.],
            ],
            EDGE,
        );
        head(
            part,
            &[
                [65., -71., 89., 91.],
                [165., -87., 44., 79.],
                [214., -124., 8., 67.],
            ],
            CERAMIC,
        );
        part.block(vec3(0., 0., 0.), vec3(91., 124., 97.), STEEL);
        part.rod(vec3(0., 0., -102.), vec3(0., 0., 102.), 72., BLUED);
        part.rod(vec3(0., 0., -107.), vec3(0., 0., 107.), 48., BRASS);
        part.rod(vec3(0., 0., -109.), vec3(0., 0., 109.), 31., CRIMSON);
    } else {
        // Mismatched replacement parts on a salvaged pick. One end tapers
        // to the tooth and the opposite end is a short, broad adze.
        head(
            part,
            &[
                [-350., -195., 73., 16.],
                [-291., -157., 67., 52.],
                [-158., -79., 88., 65.],
                [-79., -91., 126., 85.],
                [85., -88., 130., 88.],
                [237., -11., 88., 52.],
                [410., -44., 14., 31.],
                [495., -78., -42., 16.],
            ],
            STEEL,
        );
        head(
            part,
            &[[-398., -217., 93., 5.], [-349., -195., 73., 16.]],
            EDGE,
        );
        head(
            part,
            &[[494., -78., -42., 16.], [553., -108., -101., 4.]],
            EDGE,
        );
        part.block(vec3(0., 21., 0.), vec3(101., 115., 91.), BLUED);
        part.rod(vec3(0., 25., -105.), vec3(0., 25., 105.), 57., RUST);
        part.rod(vec3(0., 25., -110.), vec3(0., 25., 110.), 31., BRASS);
    }
}

fn hammer(part: &mut Part, crown: bool) {
    let finish = if crown { CERAMIC } else { STEEL };
    let stripe = if crown { INDICATOR } else { RUST };
    // Octagonal opposing anvils, compression plates and insulated actuator.
    for s in [-1., 1.] {
        let x = s * 370.;
        part.rod(vec3(s * 109., 0., 0.), vec3(x, 0., 0.), 176., INK);
        part.rod(vec3(s * 199., 0., 0.), vec3(s * 267., 0., 0.), 203., BLUED);
        part.rod(vec3(s * 216., 0., 0.), vec3(s * 248., 0., 0.), 207., stripe);
        let sections = [
            [x - 121., -151., 151., 157.],
            [x - 82., -201., 201., 193.],
            [x + 82., -201., 201., 193.],
            [x + 121., -151., 151., 157.],
        ];
        head(part, &sections, finish);
        part.block(vec3(x + s * 125., 0., 0.), vec3(13., 138., 140.), BLUED);
        for y in [-67., 0., 67.] {
            part.block(vec3(x + s * 141., y, 0.), vec3(5., 15., 134.), STEEL);
        }
        for h in [-1., 1.] {
            part.rod(
                vec3(x, h * 131., -195.),
                vec3(x, h * 131., 195.),
                19.,
                BLUED,
            );
        }
    }
    part.block(Vec3::ZERO, vec3(173., 151., 165.), BLUED);
    part.rod(vec3(0., 0., -191.), vec3(0., 0., 191.), 137., STEEL);
    part.rod(vec3(0., 0., -196.), vec3(0., 0., 196.), 114., INK);
    part.rod(
        vec3(0., 0., -201.),
        vec3(0., 0., 201.),
        77.,
        if crown { BRASS } else { RUST },
    );
    part.rod(vec3(0., 0., -207.), vec3(0., 0., 207.), 41., stripe);
}

fn tool(crown: bool, heavy: bool) -> Part {
    let mut part = Part::default();
    let length = if heavy { 1980. } else { 1630. };
    let stem = if crown { BLUED } else { WALNUT };
    let accent = if crown { BRASS } else { RUST };
    let radius = if heavy { 90. } else { 88. };
    // Wood or composite haft, wrapped grip, ferrules, and a retaining saddle.
    part.taper(
        Vec3::Y * 109.,
        Vec3::NEG_Y * length,
        radius + 9.,
        radius,
        stem,
    );
    part.rod(Vec3::NEG_Y * 72., Vec3::NEG_Y * 326., radius + 19., STEEL);
    part.rod(Vec3::NEG_Y * 147., Vec3::NEG_Y * 272., radius + 26., BLUED);
    part.rod(Vec3::NEG_Y * 289., Vec3::NEG_Y * 309., radius + 23., accent);
    let grip = length - 736.;
    part.rod(
        Vec3::NEG_Y * grip,
        Vec3::NEG_Y * (length - 35.),
        radius + 7.,
        if crown { INK } else { LEATHER },
    );
    for i in 0..10 {
        let y = grip + 18. + i as f32 * 71.;
        part.rod(
            Vec3::NEG_Y * y,
            Vec3::NEG_Y * (y + 19.),
            radius + 11.,
            if i == 0 || i == 9 { accent } else { BLUED },
        );
    }
    part.taper(
        Vec3::NEG_Y * (length - 54.),
        Vec3::NEG_Y * length,
        radius + 16.,
        radius + 23.,
        STEEL,
    );
    part.rod(
        Vec3::NEG_Y * length,
        Vec3::NEG_Y * (length + 23.),
        radius + 21.,
        accent,
    );
    // Socket points inward, bridging the gap to the rear quarter of the hip.
    if heavy {
        let link = saddle(crown);
        let joint = vec3(0., -198., 0.);
        part.rod(link, joint, 96., INK);
        part.rod(link, link.lerp(joint, 0.55), 128., STEEL);
        part.rod(link.lerp(joint, 0.46), link.lerp(joint, 0.62), 131., accent);
        hammer(&mut part, crown);
    } else {
        let first = part.vertices.len();
        axe(&mut part, crown);
        if crown {
            // Vanguard carries the axe on the opposite hip. Turn the cutting
            // edge away from the thigh while keeping the socket inboard.
            for v in &mut part.vertices[first..] {
                for axis in [0, 2] {
                    v.position[axis] = -v.position[axis];
                    v.normal[axis] = -v.normal[axis];
                    v.outline_normal[axis] = -v.outline_normal[axis];
                }
            }
        }
    }
    part.finish(false)
}

fn clip(crown: bool) -> Part {
    let mut part = Part::default();
    let side = if crown { -1. } else { 1. };
    let finish = if crown { CERAMIC } else { BLUED };
    let pin = vec3(-side * 272., -251., 0.);
    part.block(pin, vec3(158., 96., 145.), INK);
    part.block(pin + Vec3::X * side * 95., vec3(76., 104., 158.), finish);
    for sign in [-1., 1.] {
        let tab = vec3(-side * 64., -250., sign * 122.);
        part.block(tab, vec3(83., 64., 22.), STEEL);
        part.rod(
            tab + Vec3::Z * sign * 20.,
            tab + Vec3::Z * sign * 31.,
            28.,
            if crown { CRIMSON } else { BRASS },
        );
    }
    part.finish(false)
}

pub fn append(out: &mut DynamicMeshes, c: &FrameCombatSnapshot, stride: crate::motion::Stride) {
    let (crown, heavy) = match c.kind {
        FrameModelKind::Minuteman => (false, false),
        FrameModelKind::Vanguard => (true, false),
        FrameModelKind::IronwallSapper => (false, true),
        FrameModelKind::Aegis => (true, true),
        _ => return,
    };
    // A drawn siege hammer already occupies the right hand. Its stowed
    // counterpart would cross the wrist when lowered beside the hip.
    if c.downed
        || (heavy
            && c.primary_weapon
                .is_some_and(crate::frame_visuals::is_hammer))
    {
        return;
    }
    static TOOLS: [OnceLock<Part>; 4] = [const { OnceLock::new() }; 4];
    let gear =
        TOOLS[usize::from(crown) * 2 + usize::from(heavy)].get_or_init(|| tool(crown, heavy));
    let side = if crown { -1. } else { 1. };
    if !heavy {
        static CLIPS: [OnceLock<Part>; 2] = [const { OnceLock::new() }; 2];
        let keeper = crate::frame_visuals::belt::keeper(c, stride);
        CLIPS[crown as usize]
            .get_or_init(|| clip(crown))
            .place_on_buffers(
                &mut out.outlined_verts,
                &mut out.outlined_indices,
                keeper.center,
                keeper.palm,
                0.001,
            );
        let grip = stride.belt.map_or(keeper, |d| d.held);
        let rot = grip.palm * Quat::from_rotation_y(side * std::f32::consts::FRAC_PI_2);
        gear.place_on_buffers(
            &mut out.outlined_verts,
            &mut out.outlined_indices,
            grip.center + rot * Vec3::Y * 1.237,
            rot,
            0.001,
        );
        return;
    }
    let y = if crown { 3.55 } else { 3.92 };
    let hip = vec3(side * 1.12, y, 0.72);
    let body = c.tilt_rotation();
    let rest = Quat::from_rotation_z(0.2 * side)
        * Quat::from_rotation_x(-0.21)
        * Quat::from_rotation_y(-0.56 * side);
    // A hinged retaining saddle lets the haft hang under its own weight
    // when the pilot banks or lunges. Keep the actual mounting pin fixed.
    let scale = if crown { 0.00091 } else { 0.001 };
    let pin = saddle(crown) * scale;
    let (anchor, pelvis, trail) = stride.belt_pose(hip + rest * pin);
    let tilt = body * pelvis;
    let up = tilt * Vec3::Y;
    let plumb = Quat::from_rotation_arc(up, Vec3::Y);
    let rot = Quat::IDENTITY.slerp(plumb, 0.58) * tilt * Quat::from_rotation_x(trail) * rest;
    gear.place_on_buffers(
        &mut out.outlined_verts,
        &mut out.outlined_indices,
        c.position + body * anchor - rot * pin,
        rot,
        scale,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stowed_gear_has_finite_outward_faces() {
        for crown in [false, true] {
            for heavy in [false, true] {
                let part = tool(crown, heavy);
                for face in part.indices.as_chunks::<3>().0 {
                    let v = |i: u32| Vec3::from_array(part.vertices[i as usize].position);
                    let a = v(face[0]);
                    let d = (v(face[1]) - a).cross(v(face[2]) - a);
                    assert!(d.dot(Vec3::from_array(part.vertices[face[0] as usize].normal)) > 0.);
                }
            }
        }
    }
}
