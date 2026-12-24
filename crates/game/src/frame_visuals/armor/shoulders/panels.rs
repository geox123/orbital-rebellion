//! Access covers on the forward faces, cooling slots on the rear faces.
//! The aperture replaces a shell facet so its recess stays visible edge-on.
use super::*;

pub(super) fn bay(kind: FrameModelKind) -> usize {
    use FrameModelKind::*;
    match kind {
        Minuteman | Prototype | RangerCourier | LonghunterRifleman => 2,
        IronwallSapper | Vanguard | Spectre | Aegis | Arbalest => 3,
    }
}

// Rings run counterclockwise as seen from outside the shell.
pub(super) fn join<const N: usize>(p: &mut Part, a: [Vec3; N], b: [Vec3; N], color: Color) {
    for i in 0..N {
        let j = (i + 1) % N;
        flat(p, &[a[i], a[j], b[j], b[i]], color);
    }
}

struct Face {
    corners: [Vec3; 4],
    normal: Vec3,
}

impl Face {
    // Each facet tapers toward the outer station. Coordinates follow its
    // actual edges. Depth is in millimetres along the facet normal.
    fn at(&self, u: f32, v: f32, depth: f32) -> Vec3 {
        let [a, b, c, d] = self.corners;
        a.lerp(b, u).lerp(d.lerp(c, u), v) + self.normal * depth
    }

    fn octagon(&self, inset: f32, depth: f32) -> [Vec3; 8] {
        let a = inset;
        let b = 1. - inset;
        let k = (b - a) * 0.115;
        [
            (a + k, a),
            (b - k, a),
            (b, a + k),
            (b, b - k),
            (b - k, b),
            (a + k, b),
            (a, b - k),
            (a, a + k),
        ]
        .map(|(u, v)| self.at(u, v, depth))
    }

    fn fastener(&self, p: &mut Part, u: f32, finish: Color) {
        let center = self.at(u, 0.665, -5.);
        let right = Vec3::NEG_Y.cross(self.normal);
        let radius = ((self.corners[1] - self.corners[0]).x * 0.074).clamp(5., 15.);
        let hex = |height: f32, scale: f32| -> [Vec3; 6] {
            std::array::from_fn(|i| {
                let (s, c) = (i as f32 * TAU / 6.).sin_cos();
                center + self.normal * height + (right * c - Vec3::Y * s) * radius * scale
            })
        };
        let flange = hex(2., 1.);
        let head = hex(8., 0.81);
        let socket = hex(8., 0.39);
        let bottom = hex(4., 0.30);
        join(p, hex(0., 1.19), flange, INK);
        join(p, flange, head, STEEL);
        join(p, head, socket, finish);
        join(p, socket, bottom, BLUED);
        flat(p, &bottom, INK);
    }

    // A narrow, uneven bead runs along the upper edge of the repair.
    fn weld(&self, p: &mut Part) {
        let row = |u: f32, h: f32| {
            [
                self.at(u, 0.014, 0.),
                self.at(u, 0.036, h),
                self.at(u, 0.059, 0.),
            ]
        };
        let mut a = row(0.16, 2.);
        flat(p, &a, STEEL);
        for (i, h) in [6., 3., 7., 4., 6., 3., 5., 2.].into_iter().enumerate() {
            let b = row(0.16 + (i + 1) as f32 * 0.085, h);
            flat(
                p,
                &[a[0], b[0], b[1], a[1]],
                if i % 2 == 0 { EDGE } else { WEATHERED },
            );
            flat(p, &[a[1], b[1], b[2], a[2]], STEEL);
            a = b;
        }
        a.reverse();
        flat(p, &a, STEEL);
    }
}

pub(super) fn cut(p: &mut Part, kind: FrameModelKind, corners: [Vec3; 4], paint: Color) {
    use FrameModelKind::*;
    let crown = kind.base_rig() == BaseRigLineage::CrownGen4;
    let normal = (corners[1] - corners[0])
        .cross(corners[3] - corners[0])
        .normalize();
    let face = Face { corners, normal };
    let outer = face.octagon(0.075, 0.);
    for i in 0..4 {
        let j = i * 2;
        flat(
            p,
            &[corners[i], corners[(i + 1) % 4], outer[j + 1], outer[j]],
            paint,
        );
        flat(p, &[corners[i], outer[j], outer[(j + 7) % 8]], paint);
    }

    let lip = face.octagon(0.115, -7.);
    let rear = normal.z > 0.;
    let trim = match kind {
        Aegis | Arbalest if rear => BRASS,
        IronwallSapper | LonghunterRifleman => WEATHERED,
        _ => EDGE,
    };
    join(p, outer, lip, trim);
    if rear {
        let well = face.octagon(0.14, -32.);
        join(p, lip, well, BLUED);
        flat(p, &well, INK);
        let count = match kind.role() {
            FrameRole::Breacher => 5,
            FrameRole::Recon => 2,
            _ => 3,
        };
        let pitch = 0.63 / count as f32;
        for i in 0..count {
            let v = 0.19 + pitch * i as f32;
            let slat = |t, depth| [0.23, 0.77].map(|u| face.at(u, v + pitch * t, depth));
            let [a, b] = slat(0., -32.);
            let [c, d] = slat(0.44, -9.);
            let [e, f] = slat(0.56, -9.);
            let [g, h] = slat(0.56, -32.);
            flat(p, &[a, b, d, c], STEEL);
            flat(p, &[c, d, f, e], if crown { EDGE } else { WEATHERED });
            flat(p, &[a, c, e, g], BLUED);
            flat(p, &[b, h, f, d], BLUED);
            flat(p, &[e, f, h, g], BLUED);
        }
    } else {
        let gasket = face.octagon(0.145, -17.);
        let lid = face.octagon(0.185, -5.);
        join(p, lip, gasket, INK);
        join(p, gasket, lid, if crown { STEEL } else { BLUED });
        let enamel = match kind {
            LonghunterRifleman => NAVY,
            IronwallSapper => BONE,
            _ => paint,
        };
        flat(p, &lid, enamel);
        if !crown {
            face.weld(p);
        }
        // Leave the long-range sight housing clean beside its broad sash.
        if kind != Arbalest {
            let (a, b, accent) = match kind {
                Vanguard | Spectre => (0.235, 0.55, STRIPE),
                Aegis => (0.305, 0.405, BRASS),
                LonghunterRifleman => (0.29, 0.415, BONE),
                _ => (0.305, 0.495, NAVY),
            };
            flat(
                p,
                &[
                    face.at(0.28, a, -3.),
                    face.at(0.76, a, -3.),
                    face.at(0.71, b, -3.),
                    face.at(0.24, b, -3.),
                ],
                accent,
            );
        }
        for u in [0.32, 0.68] {
            face.fastener(p, u, if crown { BRASS } else { EDGE });
        }
    }
}

#[test]
fn hatches_and_vents_stay_inside_their_tapered_bays() {
    for kind in FrameModelKind::ROSTER_ALL {
        let i = bay(kind);
        let a = ring(sections(kind)[i]);
        let b = ring(sections(kind)[i + 1]);
        for j in [2, 6] {
            let corners = [a[j], b[j], b[j + 1], a[j + 1]];
            let n = (b[j] - a[j]).cross(a[j + 1] - a[j]).normalize();
            let mut p = Part::default();
            cut(&mut p, kind, corners, BONE);
            let mut recess = 0_f32;
            for v in &p.vertices {
                let point = Vec3::from_array(v.position);
                let depth = (point - a[j]).dot(n);
                recess = recess.min(depth);
                assert!(depth <= if j == 2 { 0.01 } else { 7.01 });
                for edge in 0..4 {
                    let from = corners[edge];
                    let along = (corners[(edge + 1) % 4] - from).normalize();
                    let inside = (point - from).dot(n.cross(along));
                    assert!(inside >= -0.01, "{kind:?} edge {edge} at {point:?}");
                }
            }
            let depth = if j == 2 { 32. } else { 17. };
            assert!((recess + depth).abs() < 0.01);
        }
    }
}
