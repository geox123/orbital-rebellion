//! Split hip guards. The hinge rides the belt, while the thigh can push
//! its plate outward without moving the other leg's armor.
use super::*;
use crate::motion::Stride;

fn guard(kind: FrameModelKind, rear: bool) -> Part {
    if kind == FrameModelKind::Spectre {
        return vane(rear);
    }
    let mut p = Part::default();
    let crown = kind.base_rig() == BaseRigLineage::CrownGen4;
    let steel = if crown {
        CERAMIC
    } else if kind == FrameModelKind::IronwallSapper {
        NAVY
    } else {
        BONE
    };
    let trim = if crown { STRIPE } else { NAVY };
    // Recess the hinge into the plate. Local +Z is the painted face.
    p.rod(vec3(-202., -35., -23.), vec3(202., -35., -23.), 74., INK);
    p.rod(vec3(-139., -35., -23.), vec3(139., -35., -23.), 78., STEEL);
    panel(
        &mut p,
        vec3(0., -343., -46.),
        vec3(294., 346., 94.),
        34.,
        BLUED,
    );
    panel(
        &mut p,
        vec3(0., -365., 19.),
        vec3(280., 326., 70.),
        35.,
        steel,
    );
    // The rear cassette has a louvered port. Front access doors have a
    // stamped generation number and an edge stripe below the latch.
    if rear {
        panel(
            &mut p,
            vec3(0., -257., 90.),
            vec3(181., 119., 21.),
            14.,
            INK,
        );
        for y in [-196., -254., -312.] {
            p.block(
                vec3(0., y, 114.),
                vec3(145., 12., 9.),
                if crown { STEEL } else { WEATHERED },
            );
        }
        p.block(vec3(0., -535., 90.), vec3(162., 18., 4.), trim);
    } else {
        panel(
            &mut p,
            vec3(0., -197., 94.),
            vec3(132., 90., 26.),
            16.,
            STEEL,
        );
        panel(
            &mut p,
            vec3(0., -193., 113.),
            vec3(110., 66., 18.),
            11.,
            if crown { BRASS } else { WEATHERED },
        );
        p.block(vec3(0., -228., 130.), vec3(73., 6., 3.), INK);
        serial(
            &mut p,
            vec3(0., -427., 92.),
            116.,
            crown,
            if crown || steel != NAVY { BLUED } else { PAINT },
        );
        stroke(
            &mut p,
            vec3(-163., -554., 93.),
            vec3(163., -554., 93.),
            36.,
            trim,
        );
    }
    for s in [-1., 1.] {
        bolt(&mut p, vec3(s * 186., -156., 91.), 19.);
        bolt(&mut p, vec3(s * 153., -607., 91.), 16.);
    }
    // Narrow toward the hinge. Transform the normals along with the fold.
    for v in &mut p.vertices {
        let x = v.position[0];
        let k = 0.79 - v.position[1] * 0.00034;
        v.position[0] *= k;
        let n = Vec3::from_array(v.normal);
        v.normal = vec3(n.x / k, n.y + 0.00034 * x * n.x / k, n.z)
            .normalize_or(Vec3::Z)
            .to_array();
        v.outline_normal = v.normal;
    }
    enamel(p, crown)
}

// A short hinged root follows the belt. Swept ceramic fins replace the
// rectangular service doors on Spectre and echo the tips of its flight pack.
fn vane(rear: bool) -> Part {
    let mut p = Part::default();
    p.rod(vec3(-144., -38., -30.), vec3(144., -38., -30.), 80., BLUED);
    panel(
        &mut p,
        vec3(0., -344., -18.),
        vec3(238., 326., 87.),
        36.,
        STEEL,
    );
    panel(
        &mut p,
        vec3(0., -352., 31.),
        vec3(223., 339., 67.),
        35.,
        CERAMIC,
    );
    panel(&mut p, vec3(0., -164., 94.), vec3(104., 57., 21.), 11., INK);
    panel(
        &mut p,
        vec3(0., -166., 109.),
        vec3(76., 42., 14.),
        8.,
        if rear { STEEL } else { BRASS },
    );
    for sign in [-1., 1.] {
        stroke(
            &mut p,
            vec3(sign * 154., -353., 101.),
            vec3(sign * 29., -545., 101.),
            32.,
            STRIPE,
        );
        bolt(&mut p, vec3(sign * 131., -256., 102.), 14.);
    }
    for v in &mut p.vertices {
        let [x, y, _] = v.position;
        let k = 1.07 + y * 0.00072;
        v.position[0] = x * k;
        let n = Vec3::from_array(v.normal);
        v.normal = vec3(n.x / k, n.y - 0.00072 * x * n.x / k, n.z)
            .normalize_or(Vec3::Z)
            .to_array();
        v.outline_normal = v.normal;
    }
    enamel(p, true)
}

impl Fittings<'_> {
    pub fn hip_guards(&mut self, origin: Vec3, kind: FrameModelKind, stride: Stride) {
        let Some(pivots) = crate::chassis::leg_pivots(kind) else {
            return;
        };
        static CACHE: [OnceLock<[Part; 2]>; MODELS] = [const { OnceLock::new() }; MODELS];
        let panels = CACHE[kind as usize].get_or_init(|| [guard(kind, false), guard(kind, true)]);
        // Depth of each belt face in fitted Chassis coordinates.
        use FrameModelKind::*;
        let [front, back] = match kind {
            Minuteman => [-0.38, 0.53],
            RangerCourier => [-0.25, 0.41],
            IronwallSapper => [-0.46, 0.77],
            LonghunterRifleman => [-0.55, 0.42],
            Vanguard => [-0.42, 0.59],
            Spectre => [-0.45, 0.35],
            Aegis => [-0.51, 0.64],
            Arbalest => [-0.41, 0.38],
            Prototype => return,
        };
        let fin = kind == Spectre;
        let size = match kind.role() {
            FrameRole::Breacher => 1.11,
            FrameRole::Assault => 1.,
            FrameRole::Sniper => 0.9,
            FrameRole::Recon if fin => 0.93,
            FrameRole::Recon => 0.74,
        };
        let matrices = stride.matrices(kind.base_rig());
        for (side, [hip, knee, _]) in pivots.into_iter().enumerate() {
            let sign = if side == 0 { -1. } else { 1. };
            let thigh = Mat4::from_cols_array_2d(&matrices[side * 3]);
            let axis = (knee - hip).normalize();
            for (rear, depth) in [front, back].into_iter().enumerate() {
                let face = if rear == 0 { -1. } else { 1. };
                let pin = vec3(hip.x * if fin { 0.91 } else { 0.96 }, hip.y + 0.245, depth);
                let (hinge, belt, trail) = stride.belt_pose(pin);
                let swing = belt.inverse() * thigh.transform_vector3(axis) - axis;
                let lift = (swing.z * face).clamp(0., 1.);
                let turn = if rear == 0 { std::f32::consts::PI } else { 0. };
                let cant = 0.125 + 0.88 * lift + trail * 0.15;
                let rot = belt
                    * Quat::from_rotation_z(sign * if fin { 0.56 } else { 0.145 } + swing.x * 0.48)
                    * Quat::from_rotation_x(-face * cant)
                    * Quat::from_rotation_y(turn + face * sign * 0.20);
                panels[rear].place_on_buffers(
                    self.verts,
                    self.indices,
                    origin + self.rotation * hinge,
                    self.rotation * rot,
                    size * 0.001,
                );
            }
        }
    }
}

#[test]
fn hinged_plates_have_finite_surfaces_and_stay_inside_the_tool_rails() {
    for kind in FrameModelKind::ROSTER_ALL {
        for rear in [false, true] {
            let p = guard(kind, rear);
            assert!(!p.indices.is_empty());
            for v in p.vertices {
                assert!(v.position[0].abs() < 320.);
                assert!(Vec3::from_array(v.normal).is_normalized());
            }
        }
    }
}
