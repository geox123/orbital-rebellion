//! Outboard knee actuators on the eight fitted Chassis. Each end is a
//! pin on a different rigid plate. The nested sleeves share their axis.
use super::armor::Fittings;
use crate::{
    combat_visuals::viewmodel::{BLUED, BRASS, Color, INK, Part, STEEL},
    motion::Stride,
};
use glam::{Mat4, Quat, Vec3, vec3};
use orbital_rebellion_engine::{
    BaseRigLineage, FrameCombatSnapshot, FrameModelKind, FrameRole, SceneVertex,
};
use std::{f32::consts::TAU, sync::OnceLock};

struct Actuator {
    pin: Part,
    barrel: Part,
    sleeve: Part,
    rod: Part,
}

// Millimetres along +Z, then radius. Separate normals either side of
// a machined shoulder, with no internal cap faces between adjacent rings.
fn turn(profile: &[(f32, f32, Color)], cap: bool) -> Part {
    let mut part = Part::default();
    const SIDES: u32 = 10;
    for pair in profile.windows(2) {
        let [(a, r, color), (b, s, _)] = [pair[0], pair[1]];
        let first = part.vertices.len() as u32;
        for i in 0..SIDES {
            let (y, x) = (TAU * i as f32 / SIDES as f32).sin_cos();
            let n = vec3(x * (b - a), y * (b - a), r - s).normalize().to_array();
            for (z, radius) in [(a, r), (b, s)] {
                part.vertices.push(SceneVertex {
                    position: [x * radius, y * radius, z],
                    normal: n,
                    outline_normal: n,
                    color,
                    uv: [0.; 2],
                    material_id: 0,
                });
            }
            let l = first + 2 * i;
            let h = first + 2 * ((i + 1) % SIDES);
            part.indices.extend([l, h, h + 1, l, h + 1, l + 1]);
        }
    }
    if cap {
        let (z, r, color) = *profile.last().unwrap();
        let first = part.vertices.len() as u32;
        for i in 0..SIDES {
            let (y, x) = (TAU * i as f32 / SIDES as f32).sin_cos();
            part.vertices.push(SceneVertex {
                position: [x * r, y * r, z],
                normal: Vec3::Z.to_array(),
                outline_normal: Vec3::Z.to_array(),
                color,
                uv: [0.; 2],
                material_id: 0,
            });
            if i >= 2 {
                part.indices.extend([first, first + i - 1, first + i]);
            }
        }
    }
    part.finish(false)
}

fn hardware(crown: bool) -> Actuator {
    let paint = if crown {
        [0.69, 0.70, 0.68, 1.]
    } else {
        [0.087, 0.137, 0.192, 1.]
    };
    let stripe = if crown {
        [0.46, 0.046, 0.025, 1.]
    } else {
        [0.40, 0.24, 0.106, 1.]
    };
    let chrome = [0.53, 0.57, 0.60, 1.];
    let mut kit = Actuator {
        // The pivot boss reaches well inside the casting. Its outer
        // retaining ring and inset fastener face away from the leg.
        pin: turn(
            &[
                (-250., 105., BLUED),
                (-110., 136., STEEL),
                (-90., 136., INK),
                (-74., 115., BLUED),
                (65., 115., paint),
                (87., 94., paint),
                (87., 79., BRASS),
                (96., 74., BRASS),
                (96., 56., INK),
                (90., 49., STEEL),
                (104., 38., STEEL),
            ],
            true,
        ),
        barrel: turn(
            &[
                (53., 72., INK),
                (115., 91., STEEL),
                (141., 91., paint),
                (152., 82., paint),
                (319., 82., stripe),
                (356., 82., INK),
                (381., 82., BLUED),
                (404., 92., STEEL),
                (433., 92., BRASS),
                (449., 81., BLUED),
                (463., 81., INK),
                (463., 55., INK),
            ],
            false,
        ),
        sleeve: turn(
            &[
                (-272., 62., STEEL),
                (202., 62., BLUED),
                (210., 69., BLUED),
                (238., 69., chrome),
                (248., 58., INK),
                (248., 38., INK),
            ],
            false,
        ),
        rod: turn(
            &[
                (-485., 44., chrome),
                (-159., 44., BRASS),
                (-141., 44., INK),
                (-116., 63., STEEL),
                (-58., 68., STEEL),
            ],
            false,
        ),
    };
    for v in kit.pin.vertices.iter_mut().chain(&mut kit.barrel.vertices) {
        if v.color == paint || v.color == stripe {
            v.material_id = if crown { 39 } else { 38 };
        }
    }
    kit
}

#[derive(Clone, Copy)]
struct Pin {
    center: Vec3,
    axis: Vec3,
}

fn mounts(
    kind: FrameModelKind,
    [hip, knee, ankle]: [Vec3; 3],
    thigh: Mat4,
    shin: Mat4,
) -> [Pin; 2] {
    use FrameModelKind::*;
    // Distances to the outboard face at each attachment station, including
    // clearance for the gland. The slim Spectre keeps the rams tucked in.
    let (upper, lower) = match kind {
        Minuteman => (0.408, 0.395),
        RangerCourier => (0.339, 0.329),
        IronwallSapper => (0.471, 0.495),
        LonghunterRifleman => (0.431, 0.430),
        Vanguard => (0.403, 0.406),
        Spectre => (0.329, 0.272),
        Aegis => (0.472, 0.489),
        Arbalest => (0.391, 0.368),
        Prototype => unreachable!("only the eight fitted skins have leg pivots"),
    };
    let out = Vec3::X * ankle.x.signum();
    let pin = |part: Mat4, p| Pin {
        center: part.transform_point3(p),
        axis: part.transform_vector3(out).normalize(),
    };
    [
        pin(thigh, knee.lerp(hip, 0.38) + out * upper),
        pin(shin, knee.lerp(ankle, 0.35) + out * lower + Vec3::Z * 0.205),
    ]
}

impl Actuator {
    fn place(&self, out: &mut Fittings<'_>, origin: Vec3, pins: [Pin; 2], scale: f32) {
        let rot = out.rotation;
        let mut draw = |part: &Part, center: Vec3, axis: Vec3, size: f32| {
            part.place_on_buffers(
                out.verts,
                out.indices,
                origin + rot * center,
                rot * Quat::from_rotation_arc(Vec3::Z, axis),
                size,
            );
        };
        for pin in pins {
            draw(&self.pin, pin.center, pin.axis, scale);
        }
        let [upper, lower] = pins.map(|p| p.center);
        let offset = upper - lower;
        let axis = offset.normalize_or(Vec3::Y);
        // The two collars remain rigid throughout the working stroke.
        // Bound exceptional poses so no tip can emerge from its socket.
        let mm = scale.clamp(offset.length() / 1400., offset.length() / 476.);
        draw(&self.barrel, lower, axis, mm);
        draw(&self.sleeve, lower.lerp(upper, 0.5), axis, mm);
        draw(&self.rod, upper, axis, mm);
    }
}

pub(super) fn append(out: &mut Fittings<'_>, c: &FrameCombatSnapshot, stride: Stride, eye: Vec3) {
    if c.position.distance_squared(eye) > 42. * 42. {
        return;
    }
    let Some(legs) = crate::chassis::leg_pivots(c.kind) else {
        return;
    };
    let rig = c.kind.base_rig();
    let crown = rig == BaseRigLineage::CrownGen4;
    static CACHE: [OnceLock<Actuator>; 2] = [const { OnceLock::new() }; 2];
    let kit = CACHE[usize::from(crown)].get_or_init(|| hardware(crown));
    let matrices = stride.matrices(rig);
    let scale = match c.kind.role() {
        FrameRole::Recon => 0.00090,
        FrameRole::Breacher => 0.00111,
        _ => 0.001,
    };
    for (leg, pose) in legs.into_iter().zip(matrices.as_chunks::<3>().0) {
        let pins = mounts(
            c.kind,
            leg,
            Mat4::from_cols_array_2d(&pose[0]),
            Mat4::from_cols_array_2d(&pose[1]),
        );
        kit.place(out, c.position, pins, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machined_profiles_are_outward_and_materials_stay_on_their_own_faces() {
        for crown in [false, true] {
            let kit = hardware(crown);
            let mut count = kit.pin.vertices.len();
            for p in [&kit.pin, &kit.barrel, &kit.sleeve, &kit.rod] {
                count += p.vertices.len();
                for tri in p.indices.as_chunks::<3>().0 {
                    let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| p.vertices[i as usize]);
                    assert_eq!(a.material_id, b.material_id);
                    assert_eq!(a.material_id, c.material_id);
                    let [x, y, z] = [a, b, c].map(|v| Vec3::from_array(v.position));
                    let face = (y - x).cross(z - x);
                    for v in [a, b, c] {
                        let normal = Vec3::from_array(v.normal);
                        assert!(normal.is_normalized() && face.dot(normal) > 0.);
                    }
                }
            }
            assert!(count < 900);
            assert!(
                kit.barrel
                    .vertices
                    .iter()
                    .any(|v| v.material_id == if crown { 39 } else { 38 })
            );
        }
    }

    #[test]
    fn bending_the_knee_retracts_the_ram_and_keeps_both_pins_bolted_to_their_plates() {
        let kit = hardware(false);
        for kind in FrameModelKind::ROSTER_ALL {
            for sign in [-1., 1.] {
                let knee = vec3(sign * 0.8, 2.56, -0.27);
                let leg = [
                    vec3(sign * 0.54, 3.94, 0.12),
                    knee,
                    vec3(sign * 1., 0.78, 0.16),
                ];
                let rest = mounts(kind, leg, Mat4::IDENTITY, Mat4::IDENTITY);
                let mut previous = f32::INFINITY;
                for i in 0..=8 {
                    let r = Quat::from_rotation_x(-0.16 * i as f32);
                    let shin = Mat4::from_rotation_translation(r, knee - r * knee);
                    let pins = mounts(kind, leg, Mat4::IDENTITY, shin);
                    let [upper, lower] = pins.map(|p| p.center);
                    assert!(upper.distance(rest[0].center) < 1e-5);
                    assert!(lower.distance(shin.transform_point3(rest[1].center)) < 1e-5);
                    let axis = upper - lower;
                    assert!(axis.length() < previous);
                    previous = axis.length();
                    let mut vertices = Vec::new();
                    let mut indices = Vec::new();
                    let mut output = Fittings {
                        verts: &mut vertices,
                        indices: &mut indices,
                        rotation: Quat::IDENTITY,
                    };
                    kit.place(&mut output, Vec3::ZERO, pins, 0.001);
                    let mut first = 2 * kit.pin.vertices.len();
                    let mut end = 0.1;
                    for part in [&kit.barrel, &kit.sleeve, &kit.rod] {
                        let mut start = f32::INFINITY;
                        let mut last = f32::NEG_INFINITY;
                        for v in &vertices[first..first + part.vertices.len()] {
                            let p = Vec3::from_array(v.position);
                            let depth = (p - lower).dot(axis.normalize());
                            assert!(p.x * sign > 0.65);
                            assert!(
                                (p - lower)
                                    .reject_from_normalized(axis.normalize())
                                    .length()
                                    < 0.1
                            );
                            start = start.min(depth);
                            last = last.max(depth);
                        }
                        assert!(start < end);
                        end = last;
                        first += part.vertices.len();
                    }
                    assert!(end > axis.length() - 0.1);
                }
            }
        }
    }
}
