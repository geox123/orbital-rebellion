//! Hard surface fittings for the two 7 m rigs. All measurements on the
//! fabrication drawings are millimetres from the neck or shoulder pivot.
mod guards;
mod shoulders;
use shoulders::pauldron;

use crate::combat_visuals::viewmodel::{BLUED, BRASS, Color, INK, Part, STEEL};
use glam::{Mat4, Quat, Vec3, vec3};
use orbital_rebellion_engine::{BaseRigLineage, FrameModelKind, FrameRole, SceneVertex};
use std::f32::consts::TAU;
use std::sync::OnceLock;

const CERAMIC: Color = [0.77, 0.78, 0.76, 1.0];
const WEATHERED: Color = [0.40, 0.31, 0.192, 1.0];
const BONE: Color = [0.59, 0.53, 0.423, 1.0];
const EDGE: Color = [0.34, 0.34, 0.33, 1.0];
const NAVY: Color = [0.087, 0.15, 0.229, 1.0];
const STRIPE: Color = [0.38, 0.055, 0.028, 1.0];
const COPPER: Color = [0.43, 0.17, 0.061, 1.0];
const PAINT: Color = [0.84, 0.74, 0.52, 1.0];
const MODELS: usize = FrameModelKind::ROSTER_ALL.len() + 1;
pub(super) const BELL: Vec3 = vec3(0.356, -0.99, 1.032);
pub(super) const AXIS: Vec3 = vec3(0., -0.8, 0.6);

pub(super) fn panel(part: &mut Part, center: Vec3, half: Vec3, bevel: f32, color: Color) {
    let ring = |end: f32, inset: f32| {
        let x = half.x - inset;
        let y = half.y - inset;
        let z = end * (half.z - bevel + inset);
        let cut = x.min(y) * 0.37;
        [
            (x - cut, y),
            (-x + cut, y),
            (-x, y - cut),
            (-x, -y + cut),
            (-x + cut, -y),
            (x - cut, -y),
            (x, -y + cut),
            (x, y - cut),
        ]
        .map(|(x, y)| center + vec3(x, y, z))
    };
    let rings = [
        ring(-1., bevel),
        ring(-1., 0.),
        ring(1., 0.),
        ring(1., bevel),
    ];
    let mut face = |vertices: &[Vec3]| {
        let n = (vertices[1] - vertices[0])
            .cross(vertices[2] - vertices[0])
            .normalize()
            .to_array();
        let base = part.vertices.len() as u32;
        for pos in vertices {
            part.vertices.push(SceneVertex {
                position: pos.to_array(),
                normal: n,
                outline_normal: n,
                color,
                uv: [0.; 2],
                material_id: 0,
            });
        }
        for i in 2..vertices.len() as u32 {
            part.indices.extend([base, base + i - 1, base + i]);
        }
    };
    let mut front = rings[0];
    front.reverse();
    face(&front);
    face(&rings[3]);
    for pair in rings.windows(2) {
        for i in 0..8 {
            let j = (i + 1) % 8;
            face(&[pair[0][i], pair[0][j], pair[1][j], pair[1][i]]);
        }
    }
}

// Flat stencils have no side walls. Separate paint strokes leave primer
// visible around every aperture even on the distant shoulder.
fn flat(part: &mut Part, p: &[Vec3], color: Color) {
    let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize().to_array();
    let base = part.vertices.len() as u32;
    part.vertices.extend(p.iter().map(|v| SceneVertex {
        position: v.to_array(),
        normal,
        outline_normal: normal,
        color,
        uv: [0.; 2],
        material_id: 0,
    }));
    for i in 2..p.len() as u32 {
        part.indices.extend([base, base + i - 1, base + i]);
    }
}

fn stroke(part: &mut Part, a: Vec3, b: Vec3, width: f32, color: Color) {
    let across = (b - a).normalize().cross(Vec3::Z) * width * 0.5;
    flat(
        part,
        &[a + across, b + across, b - across, a - across],
        color,
    );
}

fn serial(part: &mut Part, center: Vec3, height: f32, crown: bool, color: Color) {
    let v = |x: f32, y: f32| center + vec3(x, y, 0.) * height;
    // Stencilled generation numbers, 02 or 04.
    for (x, mask) in [
        (-0.38, 0b1110111),
        (0.38, if crown { 0b0101110 } else { 0b1011101 }),
    ] {
        for (i, (a, b, c, d)) in [
            (-0.22, 0.44, 0.22, 0.44),
            (-0.24, 0.37, -0.24, 0.055),
            (0.24, 0.37, 0.24, 0.055),
            (-0.22, 0., 0.22, 0.),
            (-0.24, -0.37, -0.24, -0.055),
            (0.24, -0.37, 0.24, -0.055),
            (-0.22, -0.44, 0.22, -0.44),
        ]
        .into_iter()
        .enumerate()
        {
            if mask & (1 << i) != 0 {
                stroke(part, v(x + a, b), v(x + c, d), 0.128 * height, color);
            }
        }
    }
}

// Small captive fasteners and flexible conduits use a reduced radial mesh.
// The swept profile keeps a continuous highlight through a bend.
fn hose(part: &mut Part, start: Vec3, through: Vec3, end: Vec3, radius: f32, color: Color) {
    let axis = (through - start).cross(end - through).normalize_or(Vec3::X);
    let base = part.vertices.len() as u32;
    for i in 0..=8 {
        let t = i as f32 / 8.;
        let p = start.lerp(through, t);
        let q = through.lerp(end, t);
        let tangent = (q - p).normalize();
        let side = tangent.cross(axis);
        let center = p.lerp(q, t);
        for j in 0..8 {
            let (s, c) = (TAU * j as f32 / 8.).sin_cos();
            let n = axis * c + side * s;
            part.vertices.push(SceneVertex {
                position: (center + n * radius).to_array(),
                normal: n.to_array(),
                outline_normal: n.to_array(),
                color,
                uv: [0.; 2],
                material_id: 0,
            });
            if i < 8 {
                let a = base + 8 * i + j;
                let b = base + 8 * i + (j + 1) % 8;
                part.indices.extend([a, b, b + 8, a, b + 8, a + 8]);
            }
        }
    }
}

pub(super) fn bolt(part: &mut Part, c: Vec3, radius: f32) {
    for (offset, r, color) in [(0., 1., INK), (3., 0.70, EDGE), (6., 0.34, BLUED)] {
        let polygon: [Vec3; 6] = std::array::from_fn(|i| {
            let (s, x) = (TAU * i as f32 / 6.).sin_cos();
            c + vec3(x * r * radius, s * r * radius, offset)
        });
        flat(part, &polygon, color);
    }
}

// Apply a manufacturing transform before projecting local UVs. This lets a
// single drawing describe the left and right, and forward and rear panels.
fn fit(part: &mut Part, from: usize, origin: Vec3, rot: Quat) {
    for vertex in &mut part.vertices[from..] {
        vertex.position = (origin + rot * Vec3::from_array(vertex.position)).to_array();
        vertex.normal = (rot * Vec3::from_array(vertex.normal)).to_array();
        vertex.outline_normal = vertex.normal;
    }
}

fn weather(part: Part) -> Part {
    let mut part = part.finish(false);
    for v in &mut part.vertices {
        let p = Vec3::from_array(v.position) * 0.001;
        let n = Vec3::from_array(v.normal).abs();
        v.uv = if n.y > n.x.max(n.z) {
            [p.x, p.z]
        } else if n.x > n.z {
            [p.z, p.y]
        } else {
            [p.x, p.y]
        };
    }
    part
}

// Keep the alloy, brass and light sources on their usual materials.
// The painted parts use local metre UVs even in the dynamic armor batch.
fn enamel(part: Part, crown: bool) -> Part {
    let mut part = weather(part);
    for v in &mut part.vertices {
        if v.material_id == 15 && ![INK, STEEL, BLUED, EDGE, COPPER].contains(&v.color) {
            v.material_id = if crown { 39 } else { 38 };
        }
    }
    part
}

const FAN_HUB: Vec3 = vec3(0., -141., 1052.);

// The folded vanes face aft (+Z). One painted leading edge gives a readable
// index even when the ten blades pass too quickly to resolve individually.
fn impeller(crown: bool) -> Part {
    let mut part = Part::default();
    let mark = if crown { STRIPE } else { PAINT };
    for i in 0..10 {
        let (sn, cs) = (TAU * i as f32 / 10.).sin_cos();
        let radial = vec3(cs, sn, 0.);
        let tangent = Vec3::Z.cross(radial);
        let at = |r: f32, t: f32, h: f32| radial * r + tangent * t + Vec3::Z * h;
        let root = at(41., 6., 6.);
        let tip = at(124., 6., 10.);
        flat(
            &mut part,
            &[at(37., -10., 1.), at(119., -29., 3.), tip, root],
            STEEL,
        );
        flat(
            &mut part,
            &[root, tip, at(119., 27., 13.), at(39., 10., 9.)],
            if i == 0 { mark } else { EDGE },
        );
    }
    part.rod(Vec3::NEG_Z * 2., Vec3::Z * 19., 48., BLUED);
    bolt(&mut part, Vec3::Z * 21., 30.);
    enamel(part, crown)
}

fn pack(live: bool, crown: bool) -> Part {
    let mut part = Part::default();
    let plumbing = if crown { BRASS } else { COPPER };
    let light = |dark, cold, warm| match (live, crown) {
        (false, _) => dark,
        (_, true) => cold,
        (_, false) => warm,
    };
    panel(
        &mut part,
        vec3(0., -461., 550.),
        vec3(722., 653., 344.),
        92.,
        INK,
    );
    panel(
        &mut part,
        vec3(0., -401., 628.),
        vec3(695., 576., 312.),
        79.,
        if crown { CERAMIC } else { NAVY },
    );
    panel(
        &mut part,
        vec3(0., -302., 891.),
        vec3(277., 441., 120.),
        52.,
        if crown { STEEL } else { BLUED },
    );
    part.rod(
        vec3(0., -141., 1001.),
        vec3(0., -141., 1041.),
        163.,
        if crown { BRASS } else { STEEL },
    );
    part.rod(vec3(0., -141., 1041.), vec3(0., -141., 1050.), 134., INK);
    for i in 0..8 {
        let a = TAU * i as f32 / 8.;
        bolt(
            &mut part,
            vec3(a.cos() * 150., a.sin() * 150. - 141., 1044.),
            11.,
        );
    }
    panel(
        &mut part,
        vec3(0., -498., 1010.),
        vec3(218., 156., 11.),
        8.,
        INK,
    );
    for i in 0..5 {
        part.block(
            vec3(0., -391. - 53. * i as f32, 1024.),
            vec3(175., 12., 11.),
            STEEL,
        );
    }
    for s in [-1., 1.] {
        let x = 453. * s;
        panel(
            &mut part,
            vec3(x, -262., 931.),
            vec3(170., 370., 107.),
            45.,
            if crown { STRIPE } else { STEEL },
        );
        panel(
            &mut part,
            vec3(x, -221., 990.),
            vec3(145., 301., 73.),
            32.,
            if crown { CERAMIC } else { BLUED },
        );
        part.block(
            vec3(x, -44., 1066.),
            vec3(86., 14., 8.),
            light(STRIPE, [0.19, 1.45, 2.7, 1.], [2.1, 0.65, 0.1, 1.]),
        );
        for y in [-143., -197., -251.] {
            part.block(vec3(x, y, 1065.), vec3(79., 11., 4.), INK);
        }
        for dx in [-85., 85.] {
            for y in [-463., 13.] {
                bolt(&mut part, vec3(x + dx, y, 1066.), 17.);
            }
        }
        // Painted hot-exhaust warning, with a standoff cage carrying the
        // pressure return lines around the removable side housings.
        for i in 0..3 {
            let d = vec3(x + (i as f32 - 1.) * 54., -361., 1066.);
            stroke(
                &mut part,
                d + vec3(-24., -37., 0.),
                d + vec3(24., 37., 0.),
                27.,
                BRASS,
            );
        }
        let rail = |y| vec3(s * 694., y, 938.);
        part.rod(rail(-659.), rail(49.), 39., STEEL);
        for y in [-646., -433., -105., 16.] {
            part.rod(rail(y - 25.), rail(y + 22.), 46., BLUED);
        }
        for (offset, material) in [(0., INK), (48., plumbing)] {
            let a = vec3(s * 664., -145. + offset, 869.);
            let b = vec3(s * 911., -741. + offset, 1125.);
            let c = vec3(s * 393., -822. + offset, 927.);
            hose(&mut part, a, b, c, 18., material);
        }
        hose(
            &mut part,
            vec3(x, 94., 855.),
            vec3(x * 1.1, 277., 1040.),
            vec3(s * 179., 77., 968.),
            24.,
            plumbing,
        );
        for y in [-297., -100.] {
            let center = vec3(s * 714., y, 744.);
            part.rod(center - Vec3::X * 52., center + Vec3::X * 52., 94., BLUED);
        }
        // Ceramic insulated pipes, retaining rings, and engine bells.
        let mast = |y: f32| vec3(x + s * y * 0.17, y, 659. - y * 0.14);
        part.rod(mast(78.), mast(1047.), 75., CERAMIC);
        part.taper(mast(60.), mast(336.), 131., 108., STEEL);
        for y in [311., 660., 927., 1016.] {
            part.rod(mast(y), mast(y + 33.), 79., BLUED);
        }
        part.rod(mast(953.), mast(999.), 78., plumbing);
        part.taper(mast(1042.), mast(1073.), 74., 61., EDGE);
        part.rod(mast(1072.), mast(1076.), 49., INK);
        part.rod(
            mast(334.) + Vec3::Z * 75.,
            mast(658.) + Vec3::Z * 75.,
            12.,
            STEEL,
        );
        let tip = BELL * vec3(s, 1., 1.) * 1000.;
        let along = |mm: f32| tip + AXIS * mm;
        part.taper(along(-404.), along(-91.), 172., 207., BLUED);
        for y in [-277., -188., -98.] {
            part.rod(along(y), along(y + 33.), 215., STEEL);
        }
        part.rod(along(-68.), along(-44.), 214., BRASS);
        part.taper(along(-44.), tip, 214., 226., BLUED);
        for i in 0..12 {
            let (sn, cs) = (TAU * i as f32 / 12.).sin_cos();
            let radial = Vec3::X * cs + vec3(0., 0.6, 0.8) * sn;
            let side = AXIS.cross(radial) * 24.;
            let a = along(-187.) + radial * 222.;
            let b = along(-11.) + radial * 232.;
            flat(&mut part, &[a - side, a + side, b + side, b - side], STEEL);
        }
        part.rod(tip, along(5.), 194., INK);
        part.rod(
            along(5.),
            along(9.),
            166.,
            light(BLUED, [0.32, 1.69, 3.6, 1.], [3.6, 1.63, 0.61, 1.]),
        );
        part.rod(
            along(9.),
            along(12.),
            109.,
            light(INK, [1.95, 4.75, 7., 1.], [7., 4.2, 1.9, 1.]),
        );
    }
    enamel(part, crown)
}

// Both generations share the same neck bearing and optics carrier. Build a
// curved ceramic dome from elliptical sections with a separate, hard brow.
fn helmet(crown: bool, recon: bool) -> Part {
    let mut part = Part::default();
    let enamel = if crown {
        CERAMIC
    } else if recon {
        BONE
    } else {
        EDGE
    };
    let trim = if crown { STRIPE } else { NAVY };
    let up = |y| vec3(0., y, -116.);
    part.rod(up(-142.), up(413.), 246., BLUED);
    for y in [62., 133., 205.] {
        part.rod(up(y), up(y + 38.), 263., STEEL);
    }
    panel(
        &mut part,
        vec3(0., 523., -200.),
        vec3(366., 297., 426.),
        128.,
        BLUED,
    );
    panel(
        &mut part,
        vec3(0., 487., -354.),
        vec3(295., 219., 286.),
        96.,
        INK,
    );
    let chin_start = part.vertices.len();
    panel(
        &mut part,
        vec3(0., 347., -603.),
        vec3(221., 168., 167.),
        51.,
        if crown { CERAMIC } else { BONE },
    );
    for vertex in &mut part.vertices[chin_start..] {
        let [x, y, z] = vertex.position;
        vertex.position = [
            x * (0.48 + ((y - 198.) / 300.).clamp(0., 1.) * 0.52),
            y,
            z + (y - 443.).abs() * 0.17,
        ];
    }
    for s in [-1., 1.] {
        let first = part.vertices.len();
        panel(&mut part, Vec3::ZERO, vec3(64., 173., 238.), 52., enamel);
        fit(
            &mut part,
            first,
            vec3(247. * s, 410., -472.),
            Quat::from_rotation_z(-0.32 * s) * Quat::from_rotation_y(0.185 * s),
        );
        let ear = |x| vec3(s * x, 559., -168.);
        part.rod(ear(338.), ear(400.), 183., INK);
        part.rod(ear(400.), ear(423.), 156., enamel);
        part.rod(ear(423.), ear(438.), 112., STEEL);
        part.rod(ear(438.), ear(441.), 71., trim);
        part.rod(ear(441.), ear(448.), 37., BRASS);
        part.taper(
            vec3(s * 312., 391., -91.),
            vec3(s * 316., 782., 92.),
            55.,
            22.,
            STEEL,
        );
        part.rod(
            vec3(s * 259., 491., -704.),
            vec3(s * 134., 292., -724.),
            22.,
            if crown { STEEL } else { BLUED },
        );
    }
    let sections = [
        (546., 366., 447.),
        (620., 399., 521.),
        (721., 382., 484.),
        (831., 337., 422.),
        (911., 268., 346.),
        (972., 184., 240.),
        (1003., 93., 124.),
        (1014., 0., 0.),
    ];
    let sample = |i: usize, j: usize| {
        let (y, xr, zr) = sections[i];
        let (x, z) = (std::f32::consts::TAU * (j as f32 + 0.5) / 24.).sin_cos();
        let normal = vec3(x, ((y - 631.0_f32) / 395.).max(-0.15), z * 0.84)
            .normalize()
            .to_array();
        SceneVertex {
            position: vec3(x * xr, y, z * zr - 186.).to_array(),
            normal,
            outline_normal: normal,
            color: if i == 0 {
                INK
            } else if j == 11 || j == 12 {
                if crown { EDGE } else { WEATHERED }
            } else {
                enamel
            },
            material_id: 0,
            uv: [0.; 2],
        }
    };
    for i in 0..sections.len() - 1 {
        for j in 0..24 {
            let start = part.vertices.len() as u32;
            part.vertices.extend([
                sample(i, j),
                sample(i, j + 1),
                sample(i + 1, j),
                sample(i + 1, j + 1),
            ]);
            part.indices.extend([start, start + 1, start + 2]);
            if i + 2 < sections.len() {
                part.indices.extend([start + 1, start + 3, start + 2]);
            }
        }
    }
    for s in [-1., 1.] {
        let base = part.vertices.len();
        panel(&mut part, Vec3::ZERO, vec3(196., 56., 104.), 32., enamel);
        fit(
            &mut part,
            base,
            vec3(s * 159., if crown { 650. } else { 659. }, -622.),
            Quat::from_rotation_y(-s * 0.30)
                * Quat::from_rotation_z(s * if crown { 0.32 } else { 0.04 }),
        );
    }
    if crown || !recon {
        // Raised spine over the dome and inset face of the range sensor.
        let edge = if crown { BRASS } else { STEEL };
        let start = part.vertices.len();
        panel(&mut part, Vec3::ZERO, vec3(66., 211., 101.), 32., BLUED);
        panel(
            &mut part,
            vec3(0., 0., -45.),
            vec3(54., 207., 67.),
            26.,
            edge,
        );
        fit(
            &mut part,
            start,
            vec3(0., 899., -512.),
            Quat::from_rotation_x(0.72),
        );
        panel(
            &mut part,
            vec3(0., 1001., -104.),
            vec3(58., 96., 316.),
            37.,
            edge,
        );
        if !crown {
            part.block(vec3(0., 821., -692.), vec3(29., 39., 7.), BLUED);
        }
    }
    panel(
        &mut part,
        vec3(0., 715., 256.),
        vec3(136., 83., 63.),
        23.,
        BLUED,
    );
    part.block(
        vec3(0., 721., 321.),
        vec3(83., 28., 6.),
        [0.09, 1.25, 0.98, 1.],
    );
    for s in [-1., 1.] {
        let outer = vec3(s * 297., if crown { 620. } else { 582. }, -622.);
        let inner = vec3(0., if crown { 491. } else { 529. }, -731.);
        part.rod(inner, outer, 71., INK);
        let light = if crown {
            [1.06, 0.025, 0.012, 1.]
        } else {
            [0.04, 1.05, 1.02, 1.]
        };
        let begin = if crown && recon {
            inner.lerp(outer, 0.51)
        } else {
            inner
        };
        part.taper(
            begin - Vec3::Z * 72.,
            outer - Vec3::Z * 68.,
            if crown { 22. } else { 31. },
            13.,
            light,
        );
    }
    weather(part)
}

fn skirt() -> Part {
    let mut part = Part::default();
    for s in [-1., 1.] {
        let x = s * 415.;
        panel(
            &mut part,
            vec3(x, 0., 0.),
            vec3(366., 464., 190.),
            69.,
            BLUED,
        );
        panel(
            &mut part,
            vec3(x, -17., 34.),
            vec3(349., 425., 192.),
            80.,
            CERAMIC,
        );
        panel(
            &mut part,
            vec3(x, 118., 219.),
            vec3(192., 152., 53.),
            26.,
            STEEL,
        );
        panel(
            &mut part,
            vec3(x, 121., 250.),
            vec3(169., 129., 44.),
            23.,
            [0.53, 0.33, 0.139, 1.],
        );
        part.block(vec3(x, -201., 227.), vec3(241., 8., 4.), BLUED);
        stroke(
            &mut part,
            vec3(x - 85., 48., 296.),
            vec3(x + 84., 187., 296.),
            24.,
            BLUED,
        );
        stroke(
            &mut part,
            vec3(x - 90., 60., 297.),
            vec3(x + 79., 199., 297.),
            8.,
            EDGE,
        );
        for dx in [-98., 98.] {
            bolt(&mut part, vec3(x + dx, 121. - dx * 0.68, 297.), 15.);
        }
        for dx in [-223., 223.] {
            bolt(&mut part, vec3(x + dx, 238., 230.), 23.);
        }
        for y in [-41., -83., -125.] {
            stroke(
                &mut part,
                vec3(x - 135., y, 230.),
                vec3(x + 135., y, 230.),
                19.,
                NAVY,
            );
        }
        for x0 in [-185., 185.] {
            part.rod(
                vec3(x + x0, -263., 221.),
                vec3(x + x0, -263., 236.),
                19.,
                STEEL,
            );
        }
    }
    weather(part)
}

fn breastplate(crown: bool) -> Part {
    let mut part = Part::default();
    let enamel = if crown { CERAMIC } else { NAVY };
    // Tapered inspection covers and paired armored coolant lines from the
    // breastplate into the waist. All dimensions relative to the core face.
    for sign in [-1., 1.] {
        let first = part.vertices.len();
        panel(&mut part, Vec3::ZERO, vec3(239., 217., 128.), 53., BLUED);
        panel(
            &mut part,
            vec3(0., 0., 114.),
            vec3(227., 192., 31.),
            25.,
            enamel,
        );
        panel(
            &mut part,
            vec3(0., 27., 144.),
            vec3(156., 82., 15.),
            11.,
            if crown { STRIPE } else { BRASS },
        );
        panel(
            &mut part,
            vec3(0., 27., 160.),
            vec3(140., 61., 11.),
            8.,
            INK,
        );
        for y in [7., 48.] {
            part.block(vec3(0., y, 172.), vec3(116., 8., 7.), STEEL);
        }
        for x in [-147., 147.] {
            for y in [-112., 126.] {
                bolt(&mut part, vec3(x, y, 148.), 16.);
            }
        }
        fit(
            &mut part,
            first,
            vec3(506. * sign, 8., 213.),
            Quat::from_rotation_z(sign * 0.21) * Quat::from_rotation_y(TAU * 0.5 - sign * 0.49),
        );

        let a = vec3(479. * sign, -133., 235.);
        let b = vec3(221. * sign, -881., 303.);
        let q = |t| a.lerp(b, t);
        part.rod(q(0.), q(1.), 65., STEEL);
        part.rod(q(0.), q(0.54), 92., BLUED);
        for t in [0.27, 0.44, 0.87] {
            part.rod(q(t), q(t + 0.054), 94., if crown { EDGE } else { COPPER });
        }
        hose(
            &mut part,
            vec3(286. * sign, -95., 80.),
            vec3(443. * sign, -767., 9.),
            vec3(115. * sign, -923., 231.),
            24.,
            if crown { INK } else { COPPER },
        );
        hose(
            &mut part,
            vec3(321. * sign, -99., 129.),
            vec3(477. * sign, -814., 63.),
            vec3(128. * sign, -937., 303.),
            28.,
            BLUED,
        );
    }
    let point = |z| Vec3::Z * z;
    part.taper(point(193.), point(0.), 361., 295., BLUED);
    part.rod(point(4.), point(-19.), 273., STEEL);
    part.rod(
        point(-17.),
        point(-33.),
        232.,
        if crown { EDGE } else { BRASS },
    );
    part.rod(point(-31.), point(-44.), 202., INK);
    for i in 0..12 {
        let (s, c) = (TAU * i as f32 / 12.).sin_cos();
        part.rod(
            vec3(s * 249., c * 249., -18.),
            vec3(s * 249., c * 249., -33.),
            14.,
            INK,
        );
    }
    if !crown {
        // The Militia lantern has a protective steel cage over a warm lens.
        for x in [-69., 69.] {
            for (u, v) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::X)] {
                hose(
                    &mut part,
                    u * 198. + v * x - Vec3::Z * 31.,
                    v * x - Vec3::Z * 156.,
                    -u * 198. + v * x - Vec3::Z * 31.,
                    12.,
                    BLUED,
                );
            }
        }
    }
    weather(part)
}

fn lens(crown: bool) -> Part {
    let mut lens = Part::default();
    let hot = if crown {
        [0.77, 1.94, 2.42, 1.]
    } else {
        [2.21, 0.72, 0.11, 1.]
    };
    let core = if crown { STEEL } else { [3.11, 1.42, 0.32, 1.] };
    lens.rod(-Vec3::Z * 43., -Vec3::Z * 55., 179., hot);
    lens.taper(-Vec3::Z * 53., -Vec3::Z * 71., 154., 128., core);
    if crown {
        lens.rod(-Vec3::Z * 68., -Vec3::Z * 76., 109., BLUED);
        lens.rod(-Vec3::Z * 76., -Vec3::Z * 83., 72., hot);
    }
    weather(lens)
}

// A common bearing is used for elbow and knee actuators. The painted
// witness mark on the ring makes articulation legible from the side.
fn bearing(part: &mut Part, center: Vec3, sign: f32, crown: bool) {
    let from = part.vertices.len();
    let z = |x| Vec3::Z * x;
    part.rod(z(-288.), z(-34.), 202., INK);
    part.taper(z(-78.), z(0.), 201., 173., STEEL);
    part.rod(z(0.), z(21.), 151., if crown { CERAMIC } else { WEATHERED });
    part.rod(z(21.), z(26.), 121., BLUED);
    part.rod(z(26.), z(39.), 65., if crown { STEEL } else { BRASS });
    stroke(part, vec3(-32., -33., 42.), vec3(32., 33., 42.), 24., INK);
    for i in 0..6 {
        let (s, c) = (TAU * i as f32 / 6.).sin_cos();
        bolt(part, vec3(s * 92., c * 92., 28.), 14.);
    }
    fit(part, from, center, Quat::from_rotation_y(sign * TAU / 4.));
}

fn arm_guard(sign: f32, crown: bool) -> Part {
    let mut part = Part::default();
    bearing(&mut part, vec3(sign * 342., 0., 0.), sign, crown);
    let first = part.vertices.len();
    panel(
        &mut part,
        vec3(0., -563., 276.),
        vec3(177., 288., 86.),
        43.,
        BLUED,
    );
    panel(
        &mut part,
        vec3(0., -574., 357.),
        vec3(169., 266., 27.),
        19.,
        if crown { CERAMIC } else { NAVY },
    );
    let trim = if crown { STRIPE } else { WEATHERED };
    panel(
        &mut part,
        vec3(0., -582., 383.),
        vec3(75., 144., 11.),
        7.,
        trim,
    );
    for x in [-91., 91.] {
        for y in [-368., -772.] {
            bolt(&mut part, vec3(x, y, 388.), 14.);
        }
    }
    fit(
        &mut part,
        first,
        Vec3::ZERO,
        Quat::from_rotation_y(sign * TAU / 4.),
    );
    hose(
        &mut part,
        vec3(0., 97., 187.),
        vec3(0., -87., 471.),
        vec3(0., -569., 231.),
        41.,
        INK,
    );
    hose(
        &mut part,
        vec3(sign * 96., 54., 190.),
        vec3(sign * 96., -87., 442.),
        vec3(sign * 96., -556., 222.),
        22.,
        if crown { STEEL } else { COPPER },
    );
    weather(part)
}

fn leg_armor(sign: f32, kind: FrameModelKind) -> [Part; 2] {
    let crown = kind.base_rig() == BaseRigLineage::CrownGen4;
    let heavy = kind.role() == FrameRole::Breacher;
    let recon = kind.role() == FrameRole::Recon;
    let mut thigh = Part::default();
    let enamel = if recon {
        STEEL
    } else if crown {
        CERAMIC
    } else if heavy {
        WEATHERED
    } else {
        NAVY
    };
    let coat = match kind {
        FrameModelKind::Spectre => BLUED,
        FrameModelKind::IronwallSapper => NAVY,
        _ if crown => CERAMIC,
        _ => BONE,
    };
    let trim = if crown { STRIPE } else { WEATHERED };
    // Thigh access cover and external damper above the knee.
    let at = |x, y, z| vec3(sign * x, y, z);
    panel(
        &mut thigh,
        at(711., 3276., -314.),
        vec3(254., 319., 99.),
        51.,
        BLUED,
    );
    panel(
        &mut thigh,
        at(711., 3276., -402.),
        vec3(239., 301., 34.),
        27.,
        coat,
    );
    let front = thigh.vertices.len();
    for x in [-149., 149.] {
        for y in [-196., 196.] {
            bolt(&mut thigh, vec3(x, y, 0.), 21.);
        }
    }
    if crown {
        stroke(
            &mut thigh,
            vec3(-94., 195., 0.),
            vec3(94., 195., 0.),
            42.,
            trim,
        );
    } else {
        serial(&mut thigh, vec3(0., 0., 0.), 121., false, BLUED);
    }
    fit(
        &mut thigh,
        front,
        at(711., 3276., -439.),
        Quat::from_rotation_y(TAU / 2.),
    );
    let ram = |t| at(1002., 3720., 164.).lerp(at(1138., 2532., 114.), t);
    thigh.rod(ram(0.), ram(1.), 61., EDGE);
    thigh.rod(ram(0.), ram(0.71), 105., BLUED);
    for t in [0.04, 0.1, 0.64, 0.89] {
        thigh.rod(ram(t), ram(t + 0.046), 111., STEEL);
    }
    hose(
        &mut thigh,
        at(920., 3550., 217.),
        at(1183., 3110., 537.),
        at(998., 2574., 224.),
        31.,
        INK,
    );
    let mut shin = Part::default();
    bearing(&mut shin, at(1201., 2314., -73.), sign, crown);
    panel(
        &mut shin,
        at(844., 2280., -421.),
        vec3(189., 251., 111.),
        46.,
        BLUED,
    );
    panel(
        &mut shin,
        at(844., 2290., -506.),
        vec3(176., 231., 53.),
        43.,
        enamel,
    );
    panel(
        &mut shin,
        at(844., 2440., -549.),
        vec3(69., 71., 19.),
        13.,
        trim,
    );
    // The light reconnaissance suit leaves the ankle exposed.
    if !recon || crown {
        let guard = if kind == FrameModelKind::LonghunterRifleman {
            NAVY
        } else {
            coat
        };
        let first = shin.vertices.len();
        let w = if heavy { 337. } else { 237. };
        panel(&mut shin, vec3(0., 0., 0.), vec3(w, 496., 135.), 85., guard);
        panel(
            &mut shin,
            vec3(0., 318., -124.),
            vec3(w * 0.71, 122., 43.),
            37.,
            if crown { STRIPE } else { STEEL },
        );
        for side in [-1., 1.] {
            shin.rod(
                vec3(side * 128., -266., -132.),
                vec3(side * 128., -266., -151.),
                18.,
                BLUED,
            );
        }
        fit(
            &mut shin,
            first,
            at(976., 1381., -89.),
            Quat::from_rotation_z(sign * 0.111) * Quat::from_rotation_x(-0.104),
        );
    }
    if heavy {
        panel(
            &mut thigh,
            at(1134., 3392., 90.),
            vec3(136., 398., 310.),
            77.,
            coat,
        );
        panel(
            &mut shin,
            at(1216., 1727., 299.),
            vec3(143., 280., 316.),
            90.,
            coat,
        );
    }
    // Twin recessed pistons follow the calf. Short hoses turn back behind
    // the ankle instead of floating below the sole on a lift.
    for dx in [-87., 87.] {
        let p = |y| at(953. + dx, y, 701.);
        shin.rod(p(914.), p(1944.), 54., STEEL);
        shin.rod(p(1361.), p(1809.), 79., BLUED);
        shin.rod(p(1360.), p(1414.), 88., trim);
        hose(
            &mut shin,
            p(933.),
            at(944. + dx, 661., 747.),
            at(924. + dx, 633., 448.),
            32.,
            INK,
        );
    }
    panel(
        &mut shin,
        at(970., 1593., 699.),
        vec3(237., 212., 111.),
        54.,
        enamel,
    );
    for y in [1484., 1545., 1606., 1667.] {
        shin.block(at(970., y, 811.), vec3(152., 12., 9.), INK);
    }
    // The Crown leg is narrower with the knee farther inboard.
    if crown {
        for part in [&mut thigh, &mut shin] {
            for v in &mut part.vertices {
                let [x, y, z] = v.position;
                v.position = [x * 0.78, y * 0.896, z * 0.85];
            }
        }
    }
    [weather(thigh), weather(shin)]
}

/// Equipment bolted to the spine stays with the Chassis through a Field Graft.
fn outfit(kind: FrameModelKind) -> Part {
    let mut part = Part::default();
    let crown = kind.base_rig() == BaseRigLineage::CrownGen4;
    let role = kind.role();
    let primary = if crown {
        CERAMIC
    } else if role == FrameRole::Recon {
        BONE
    } else {
        NAVY
    };
    let dark = if crown { STEEL } else { BLUED };
    let accent = if crown { BRASS } else { WEATHERED };
    let front = if crown { -808. } else { -951. };
    // Sloping upper breastplate, with a seat for the reactor ring and
    // canvas strap buckles just inside the two shoulder bearings.
    for s in [-1., 1.] {
        if !crate::chassis::available(kind) {
            let start = part.vertices.len();
            panel(&mut part, Vec3::ZERO, vec3(271., 148., 107.), 55., dark);
            panel(
                &mut part,
                vec3(0., 7., 99.),
                vec3(259., 143., 33.),
                26.,
                primary,
            );
            for x in [-182., 182.] {
                bolt(&mut part, vec3(x, 57., 134.), 17.);
            }
            fit(
                &mut part,
                start,
                vec3(s * 448., -161., front + 204.),
                Quat::from_rotation_z(s * 0.23)
                    * Quat::from_rotation_x(-0.53)
                    * Quat::from_rotation_y(TAU * 0.5 - s * 0.43),
            );
            let start = part.vertices.len();
            panel(&mut part, Vec3::ZERO, vec3(96., 182., 53.), 29., dark);
            panel(
                &mut part,
                vec3(0., 0., 52.),
                vec3(76., 71., 23.),
                15.,
                accent,
            );
            part.block(vec3(0., 0., 76.), vec3(46., 39., 7.), INK);
            fit(
                &mut part,
                start,
                vec3(s * 524., -16., front + 235.),
                Quat::from_rotation_z(-s * 0.31)
                    * Quat::from_rotation_x(-0.59)
                    * Quat::from_rotation_y(TAU * 0.5 - s * 0.28),
            );
            if role == FrameRole::Breacher {
                // Wraparound blast collar and overlapping belt.
                panel(
                    &mut part,
                    vec3(s * 498., 98., -123.),
                    vec3(108., 211., 452.),
                    69.,
                    dark,
                );
                panel(
                    &mut part,
                    vec3(s * 530., 145., -119.),
                    vec3(93., 152., 407.),
                    52.,
                    primary,
                );
                for i in 0..3 {
                    panel(
                        &mut part,
                        vec3(s * (162. + i as f32 * 231.), -1651., -574. + i as f32 * 98.),
                        vec3(147., 168., 141.),
                        46.,
                        if i == 0 { accent } else { BLUED },
                    );
                }
            }
        }
        if role == FrameRole::Recon {
            if crown {
                // Aerospace Interceptor has exhaust nacelles outside the
                // shoulders. Each cowl continues into a swept stabilizer.
                let start = part.vertices.len();
                panel(&mut part, Vec3::ZERO, vec3(222., 607., 418.), 101., BLUED);
                panel(
                    &mut part,
                    vec3(0., 61., 0.),
                    vec3(209., 581., 432.),
                    91.,
                    CERAMIC,
                );
                panel(
                    &mut part,
                    vec3(0., 389., -435.),
                    vec3(145., 187., 31.),
                    26.,
                    INK,
                );
                for i in -2..=2 {
                    part.block(
                        vec3(0., 389. + i as f32 * 52., -469.),
                        vec3(112., 12., 9.),
                        STEEL,
                    );
                }
                panel(
                    &mut part,
                    vec3(0., -1128., 61.),
                    vec3(139., 1032., 287.),
                    87.,
                    CERAMIC,
                );
                panel(
                    &mut part,
                    vec3(0., -1416., -158.),
                    vec3(98., 706., 94.),
                    51.,
                    STEEL,
                );
                // The wing tapers aft of the intake and stays on the spine
                // even when the small shoulder cap rolls into a bank.
                for v in &mut part.vertices[start..] {
                    let sweep = (-v.position[1] - 300.).max(0.);
                    v.position[0] *= 1. - sweep * 0.00021;
                    v.position[2] += sweep * 0.25;
                }
                panel(
                    &mut part,
                    vec3(s * 208., 44., -64.),
                    vec3(15., 69., 139.),
                    10.,
                    STRIPE,
                );
                fit(
                    &mut part,
                    start,
                    vec3(s * 1164., 126., 1004.),
                    Quat::from_rotation_z(s * 0.285),
                );
                part.rod(
                    vec3(0., -169., 726.),
                    vec3(s * 1135., -45., 1012.),
                    134.,
                    BLUED,
                );
            } else {
                // Courier's two cylindrical tanks with welded caps.
                let line = |y: f32| vec3(s * (718. + 0.245 * y), y + 377., 745. - 0.096 * y);
                part.rod(line(-1136.), line(445.), 267., EDGE);
                part.taper(line(445.), line(591.), 265., 141., BONE);
                part.rod(line(582.), line(665.), 107., STEEL);
                part.taper(line(-1214.), line(-1050.), 169., 267., STEEL);
                for y in [-875., -534., 118., 376.] {
                    part.rod(line(y), line(y + 56.), 277., BLUED);
                    part.rod(line(y + 8.), line(y + 21.), 279., COPPER);
                }
                hose(
                    &mut part,
                    line(-1168.),
                    vec3(s * 1126., -1811., 318.),
                    vec3(s * 485., -1497., 143.),
                    41.,
                    COPPER,
                );
            }
        }
    }
    if role == FrameRole::Sniper {
        if crown {
            // Articulated rangefinder and rear counterweight.
            part.rod(
                vec3(-720., -319., 882.),
                vec3(-1316., 718., 608.),
                119.,
                STEEL,
            );
            panel(
                &mut part,
                vec3(-1319., 725., 463.),
                vec3(274., 226., 586.),
                96.,
                CERAMIC,
            );
            panel(
                &mut part,
                vec3(-1319., 725., -121.),
                vec3(232., 194., 45.),
                29.,
                BLUED,
            );
            part.rod(
                vec3(-1319., 725., -162.),
                vec3(-1319., 725., -186.),
                143.,
                STEEL,
            );
            part.rod(
                vec3(-1319., 725., -182.),
                vec3(-1319., 725., -203.),
                119.,
                INK,
            );
            part.rod(
                vec3(-1319., 725., -202.),
                vec3(-1319., 725., -208.),
                54.,
                BRASS,
            );
            let start = part.vertices.len();
            panel(&mut part, Vec3::ZERO, vec3(94., 1461., 167.), 67., CERAMIC);
            panel(
                &mut part,
                vec3(0., 0., -134.),
                vec3(67., 1330., 61.),
                36.,
                STEEL,
            );
            fit(
                &mut part,
                start,
                vec3(-1354., -918., 725.),
                Quat::from_rotation_z(-0.27),
            );
        } else {
            panel(
                &mut part,
                vec3(-599., -55., 703.),
                vec3(341., 709., 353.),
                78.,
                STEEL,
            );
            for y in [-405., -202., 0., 202., 405.] {
                part.block(vec3(-607., y, 1056.), vec3(246., 37., 27.), BLUED);
            }
        }
    }
    if crown && role != FrameRole::Assault && !crate::chassis::available(kind) {
        // The Vanguard alone carries the exposed blue lens. Other Crown
        // suits fair over the reactor with a swept ceramic glacis.
        let begin = part.vertices.len();
        panel(
            &mut part,
            vec3(0., -384., front - 5.),
            vec3(329., 292., 107.),
            69.,
            STEEL,
        );
        panel(
            &mut part,
            vec3(0., -311., front - 85.),
            vec3(311., 303., 73.),
            62.,
            CERAMIC,
        );
        panel(
            &mut part,
            vec3(0., -555., front - 152.),
            vec3(132., 29., 15.),
            8.,
            BRASS,
        );
        for s in [-1., 1.] {
            panel(
                &mut part,
                vec3(s * 231., -235., front - 152.),
                vec3(23., 113., 19.),
                11.,
                EDGE,
            );
            part.rod(
                vec3(s * 184., -430., front - 152.),
                vec3(s * 184., -430., front - 173.),
                17.,
                STEEL,
            );
        }
        for v in &mut part.vertices[begin..] {
            let [x, y, z] = v.position;
            let angle = 0.31;
            v.position = [x * (1. + (y + 312.) * 0.00091), y, z + angle * (y + 420.)];
            let [nx, ny, nz] = v.normal;
            v.normal = vec3(nx, ny - angle * nz, nz).normalize().to_array();
            v.outline_normal = v.normal;
        }
    }
    for j in 0..3 {
        panel(
            &mut part,
            vec3(0., -807. - j as f32 * 176., front + 232. + j as f32 * 53.),
            vec3(242. - j as f32 * 17., 119., 91.),
            47.,
            if crown { STEEL } else { primary },
        );
    }
    weather(part)
}

pub(super) struct Fittings<'a> {
    pub verts: &'a mut Vec<SceneVertex>,
    pub indices: &'a mut Vec<u32>,
    pub rotation: Quat,
}

impl Fittings<'_> {
    pub fn outfit(&mut self, neck: Vec3, kind: FrameModelKind) {
        static CACHE: [OnceLock<Part>; MODELS] = [const { OnceLock::new() }; MODELS];
        CACHE[kind as usize]
            .get_or_init(|| outfit(kind))
            .place_on_buffers(self.verts, self.indices, neck, self.rotation, 0.001);
    }
    pub fn legs(&mut self, origin: Vec3, kind: FrameModelKind, stride: crate::motion::Stride) {
        static CACHE: [OnceLock<[[Part; 2]; 2]>; MODELS] = [const { OnceLock::new() }; MODELS];
        let cache =
            CACHE[kind as usize].get_or_init(|| [leg_armor(-1., kind), leg_armor(1., kind)]);
        let matrices = stride.matrices(kind.base_rig());
        for (side, leg) in cache.iter().enumerate() {
            for (i, assembly) in leg.iter().enumerate() {
                let transform = Mat4::from_cols_array_2d(&matrices[side * 3 + i]);
                let pos = origin + self.rotation * transform.w_axis.truncate();
                let orient = self.rotation * Quat::from_mat4(&transform);
                assembly.place_on_buffers(self.verts, self.indices, pos, orient, 0.001);
            }
        }
    }
    pub fn forearm(&mut self, elbow: Vec3, wrist: Vec3, kind: FrameModelKind, right: bool) {
        static CACHE: OnceLock<[Part; 4]> = OnceLock::new();
        let cache = CACHE.get_or_init(|| {
            std::array::from_fn(|i| arm_guard(if i % 2 == 0 { -1. } else { 1. }, i >= 2))
        });
        let crown = kind.base_rig() == BaseRigLineage::CrownGen4;
        let axis = (elbow - wrist).normalize_or(self.rotation * Vec3::Y);
        let right_axis = (self.rotation * Vec3::X)
            .reject_from_normalized(axis)
            .normalize_or(self.rotation * Vec3::Z);
        let orientation = Quat::from_mat3(&glam::Mat3::from_cols(
            right_axis,
            axis,
            right_axis.cross(axis),
        ));
        cache[crown as usize * 2 + right as usize].place_on_buffers(
            self.verts,
            self.indices,
            elbow,
            orientation,
            if crown { 0.00089 } else { 0.001 },
        );
    }
    pub fn pack_pose(
        &self,
        neck: Vec3,
        powered: bool,
        kind: FrameModelKind,
        time_sec: f32,
    ) -> crate::renderer::rigid::Pose {
        static PACKS: [OnceLock<Part>; 4] = [const { OnceLock::new() }; 4];
        static FANS: [OnceLock<Part>; 2] = [const { OnceLock::new() }; 2];
        let crown = kind.base_rig() == BaseRigLineage::CrownGen4;
        let mut pose = crate::renderer::rigid::Pose::new(0.001);
        let housing =
            PACKS[2 * crown as usize + powered as usize].get_or_init(|| pack(powered, crown));
        pose.place(housing, neck, self.rotation);
        let spin = if powered {
            Quat::from_rotation_z(time_sec * if crown { 7. } else { 5. })
        } else {
            Quat::IDENTITY
        };
        let fan = FANS[crown as usize].get_or_init(|| impeller(crown));
        pose.place(
            fan,
            neck + self.rotation * (FAN_HUB * 0.001),
            self.rotation * spin,
        );
        pose
    }
    pub fn shoulder(&mut self, joint: Vec3, origin: FrameModelKind, sign: f32) {
        static CACHE: [OnceLock<Part>; 2 * MODELS] = [const { OnceLock::new() }; 2 * MODELS];
        CACHE[origin as usize * 2 + (sign < 0.) as usize]
            .get_or_init(|| pauldron(origin, sign < 0.))
            .place_on_buffers(self.verts, self.indices, joint, self.rotation, 0.001);
    }
    pub fn skirt(&mut self, base: Vec3, kind: FrameModelKind) {
        static CACHE: OnceLock<Part> = OnceLock::new();
        let crown = kind.base_rig() == BaseRigLineage::CrownGen4;
        let anchor = base
            + self.rotation
                * if crown {
                    vec3(0., 3.46, 0.58)
                } else {
                    vec3(0., 3.9, 0.64)
                };
        CACHE.get_or_init(skirt).place_on_buffers(
            self.verts,
            self.indices,
            anchor,
            self.rotation * Quat::from_rotation_x(-0.23),
            if crown { 0.00080 } else { 0.00094 },
        );
    }
    pub fn head(&mut self, neck: Vec3, origin: FrameModelKind) {
        static CACHE: [OnceLock<Part>; 4] = [const { OnceLock::new() }; 4];
        let crown = origin.base_rig() == BaseRigLineage::CrownGen4;
        let recon = origin.role() == FrameRole::Recon;
        let size = if recon { 0.00093 } else { 0.001 };
        CACHE[2 * crown as usize + recon as usize]
            .get_or_init(|| helmet(crown, recon))
            .place_on_buffers(
                self.verts,
                self.indices,
                neck - self.rotation * Vec3::Y * if crown { 0.123 } else { 0.04 },
                self.rotation,
                size,
            );
    }
    pub fn core(
        &mut self,
        neck: Vec3,
        kind: FrameModelKind,
        powered: bool,
        overloaded: bool,
        time: f32,
    ) {
        static CACHE: OnceLock<[(Part, Part); 2]> = OnceLock::new();
        let crown = kind.base_rig() == BaseRigLineage::CrownGen4;
        let (shell, glass) = &CACHE
            .get_or_init(|| std::array::from_fn(|i| (breastplate(i == 1), lens(i == 1))))
            [crown as usize];
        let anchor = neck + self.rotation * vec3(0., -0.421, if crown { -0.773 } else { -0.927 });
        let size = if crown { 0.00087 } else { 0.001 };
        shell.place_on_buffers(self.verts, self.indices, anchor, self.rotation, size);
        if crown && kind.role() != FrameRole::Assault {
            return;
        }
        let from = self.verts.len();
        glass.place_on_buffers(self.verts, self.indices, anchor, self.rotation, size);
        let intensity = if overloaded {
            5. + 2. * (time * 18.).sin()
        } else if powered {
            0.64 + 0.06 * (time * 3.1).sin()
        } else {
            0.36
        };
        for v in &mut self.verts[from..] {
            if v.material_id == 8 {
                for channel in &mut v.color[..3] {
                    *channel *= intensity;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_powered_impellers_turn_inside_their_fixed_rings() {
        for kind in [FrameModelKind::Minuteman, FrameModelKind::Arbalest] {
            let crown = kind.base_rig() == BaseRigLineage::CrownGen4;
            let sample = |powered, time| {
                Fittings {
                    verts: &mut Vec::new(),
                    indices: &mut Vec::new(),
                    rotation: Quat::IDENTITY,
                }
                .pack_pose(Vec3::ZERO, powered, kind, time)
                .posed_mesh()
                .0
            };
            let rest = sample(false, 0.);
            let parked = sample(false, 0.25);
            assert!(
                rest.iter()
                    .zip(parked)
                    .all(|(a, b)| a.position == b.position)
            );
            assert!(rest.iter().all(|v| v.material_id != 8));

            let start = sample(true, 0.);
            let spun = sample(true, 0.25);
            let boundary = start.len() - impeller(crown).vertices.len();
            let mut moved = false;
            for (i, (a, b)) in start.iter().zip(spun).enumerate() {
                if i < boundary {
                    assert_eq!(a.position, b.position);
                } else {
                    let local = Vec3::from_array(b.position) - FAN_HUB * 0.001;
                    assert!(local.truncate().length() < 0.134);
                    assert_eq!(a.position[2], b.position[2]);
                    moved |= a.position != b.position;
                }
            }
            assert!(moved);
            let light = start.iter().find(|v| v.material_id == 8).unwrap();
            assert_eq!(light.color[2] > light.color[0], crown);
        }
    }

    #[test]
    fn armor_surfaces_are_finite_and_face_out_of_each_triangle() {
        for part in [
            pack(true, false),
            pack(false, true),
            impeller(false),
            impeller(true),
            pauldron(FrameModelKind::Minuteman, false),
            pauldron(FrameModelKind::Arbalest, true),
            helmet(true, false),
            helmet(false, true),
            skirt(),
            lens(true),
            lens(false),
            breastplate(true),
            breastplate(false),
            arm_guard(-1., true),
            arm_guard(1., false),
        ]
        .into_iter()
        .chain(FrameModelKind::ROSTER_ALL.into_iter().flat_map(|kind| {
            let [thigh, shin] = leg_armor(1., kind);
            [outfit(kind), thigh, shin, pauldron(kind, true)]
        })) {
            for f in part.indices.as_chunks::<3>().0 {
                let p = |i: usize| Vec3::from_array(part.vertices[f[i] as usize].position);
                let n = Vec3::from_array(part.vertices[f[0] as usize].normal);
                assert!((p(1) - p(0)).cross(p(2) - p(0)).dot(n) > 0.);
            }
        }
    }
}
