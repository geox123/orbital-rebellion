//! Shoulder shells from lineup sheets 18 and 19. Each station describes
//! an octagonal cross section along the axle, in millimetres measured
//! outward from the shoulder. The front bearing faces -Z.
use super::*;

mod panels;

type Station = [f32; 4]; // outboard distance, underside, top, half depth

fn sections(kind: FrameModelKind) -> &'static [Station] {
    use FrameModelKind::*;
    match kind {
        Minuteman | Prototype => &[
            [-200., -26., 415., 330.],
            [-128., -65., 482., 366.],
            [180., -142., 393., 399.],
            [302., -234., 262., 392.],
            [479., -204., 15., 342.],
        ],
        RangerCourier => &[
            [-90., 53., 331., 182.],
            [68., 54., 320., 250.],
            [196., -65., 204., 307.],
            [270., -304., 76., 282.],
            [325., -329., -67., 230.],
        ],
        IronwallSapper => &[
            [-205., -88., 462., 487.],
            [-78., -146., 565., 537.],
            [172., -180., 508., 597.],
            [390., -216., 385., 603.],
            [607., -279., 168., 554.],
            [762., -209., -29., 456.],
        ],
        LonghunterRifleman => &[
            [-178., -32., 460., 385.],
            [-96., -59., 528., 415.],
            [183., -142., 434., 452.],
            [425., -206., 220., 458.],
            [558., -133., 10., 389.],
        ],
        Vanguard => &[
            [-199., -54., 278., 314.],
            [-93., -101., 411., 409.],
            [164., -171., 399., 462.],
            [288., -131., 337., 470.],
            [481., -58., 202., 431.],
            [582., -10., 67., 352.],
        ],
        Spectre => &[
            [-145., 47., 233., 186.],
            [-48., 9., 325., 245.],
            [92., -35., 297., 307.],
            [204., -113., 210., 332.],
            [309., -247., 62., 307.],
            [354., -308., -120., 217.],
        ],
        Aegis => &[
            [-227., -116., 394., 394.],
            [-147., -154., 532., 498.],
            [194., -234., 511., 587.],
            [363., -209., 467., 609.],
            [653., -73., 292., 563.],
            [777., -15., 117., 524.],
        ],
        Arbalest => &[
            [-220., -194., 124., 276.],
            [-84., -207., 235., 367.],
            [221., -189., 342., 402.],
            [382., -44., 403., 374.],
            [708., 122., 456., 314.],
        ],
    }
}

fn ring([x, base, top, r]: Station) -> [Vec3; 8] {
    let cut = ((top - base) * 0.21).min(104.);
    let edge = 0.72 * r;
    [
        (base, -edge),
        (base, edge),
        (base + cut, r),
        (top - cut, r),
        (top, edge),
        (top, -edge),
        (top - cut, -r),
        (base + cut, -r),
    ]
    .map(|(y, z)| vec3(x, y, z))
}

// Explicit outward normals, including the mirrored shoulder. Split the
// angled quads so the lighting follows each bevel through the turn.
fn shell(
    part: &mut Part,
    profile: &[Station],
    coat: Color,
    rim: Color,
    kind: Option<FrameModelKind>,
) {
    let mut front = ring(profile[0]);
    flat(part, &front, STEEL);
    for (i, pair) in profile.windows(2).enumerate() {
        let back = ring(pair[1]);
        for j in 0..8 {
            let k = (j + 1) % 8;
            let paint = match (kind, i, j) {
                (Some(FrameModelKind::IronwallSapper), 3, 2..=6) => STEEL,
                (Some(FrameModelKind::Arbalest), 2, 2..=6) => STRIPE,
                (_, _, 0) => BLUED,
                (_, _, 1 | 7) => rim,
                _ => coat,
            };
            if let Some(model) = kind
                && matches!(j, 2 | 6)
                && i == panels::bay(model)
            {
                panels::cut(part, model, [front[j], back[j], back[k], front[k]], paint);
                continue;
            }
            flat(part, &[front[j], back[j], back[k]], paint);
            flat(part, &[front[j], back[k], front[k]], paint);
        }
        front = back;
    }
    front.reverse();
    flat(part, &front, rim);
}

fn bearing(p: &mut Part, r: f32, depth: f32, kind: FrameModelKind) {
    let crown = kind.base_rig() == BaseRigLineage::CrownGen4;
    let v = |z| vec3(0., -36., z);
    p.rod(v(-depth), v(depth), r, INK);
    for d in [-1., 1.] {
        let at = |z| v(d * (depth + z));
        p.rod(at(-10.), at(4.), r * 0.89, STEEL);
        p.rod(at(4.), at(25.), r * 0.82, BLUED);
        use FrameModelKind::*;
        if kind == Vanguard {
            // Hexagonal steps close the sides of the ceramic drive cover.
            let hex = |depth: f32, radius: f32| -> [Vec3; 6] {
                std::array::from_fn(|i| {
                    let (s, c) = (i as f32 * TAU / 6.).sin_cos();
                    at(depth) + vec3(c, d * s, 0.) * radius * r
                })
            };
            let mut face = hex(24., 0.79);
            for (depth, radius, color) in
                [(29., 0.75, INK), (37., 0.64, EDGE), (44., 0.51, CERAMIC)]
            {
                let next = hex(depth, radius);
                panels::join(p, face, next, color);
                face = next;
            }
            flat(p, &face, CERAMIC);
        } else if kind == Aegis {
            p.taper(at(24.), at(42.), r * 0.82, r * 0.70, BRASS);
            p.rod(at(42.), at(53.), r * 0.69, BRASS);
            let line = vec3(0.59, 0.81, 0.) * r * 0.66;
            p.rod(at(54.) - line, at(54.) + line, 9., WEATHERED);
        } else {
            p.rod(at(25.), at(42.), r * 0.67, if crown { BRASS } else { EDGE });
            p.rod(at(42.), at(48.), r * 0.52, INK);
            p.taper(
                at(48.),
                at(62.),
                r * 0.47,
                r * 0.37,
                if crown { BRASS } else { STEEL },
            );
            if !crown {
                for i in 0..6 {
                    let (s, c) = (i as f32 * TAU / 6.).sin_cos();
                    let bolt = vec3(s, c, 0.) * r * 0.60;
                    p.rod(at(41.) + bolt, at(47.) + bolt, r * 0.055, INK);
                }
            }
        }
    }
}

pub(super) fn pauldron(kind: FrameModelKind, left: bool) -> Part {
    use FrameModelKind::*;
    let crown = kind.base_rig() == BaseRigLineage::CrownGen4;
    let heavy = kind.role() == FrameRole::Breacher;
    let light = kind.role() == FrameRole::Recon;
    let mut p = Part::default();
    let coat = if crown {
        CERAMIC
    } else if heavy {
        NAVY
    } else {
        BONE
    };
    let rim = if crown { BLUED } else { WEATHERED };
    let profile = sections(kind);
    let r = if light {
        165.
    } else if heavy {
        266.
    } else {
        208.
    };
    let bearing_depth = match kind {
        Aegis => 582.,
        IronwallSapper => 597.,
        Vanguard => 447.,
        Spectre => 309.,
        RangerCourier => 279.,
        Arbalest => 372.,
        LonghunterRifleman => 449.,
        _ => 395.,
    };
    bearing(&mut p, r * 0.87, bearing_depth, kind);
    // A separated lower lame slides under the roof. The scout has an
    // exposed hinge. A second full cap would obscure the flight nacelle.
    if !light {
        let w = profile.last().unwrap()[0];
        let h = if heavy { 530. } else { 419. };
        let d = if heavy { 468. } else { 345. };
        let under = if crown { STRIPE } else { STEEL };
        let lower = if kind == Arbalest {
            [
                [120., -242., 143., 316.],
                [314., -282., 157., 305.],
                [469., -275., 92., 241.],
            ]
        } else {
            [
                [43., -0.62 * h, 54., d * 0.71],
                [w * 0.57, -h, 92., d],
                [w * 0.95, -0.89 * h, -0.18 * h, d * 0.87],
            ]
        };
        shell(&mut p, &lower, coat, under, None);
    }
    shell(&mut p, profile, coat, rim, Some(kind));
    if !crown && !light {
        // A rolled inner lip and a worn steel doubler over the outer panel.
        let a = profile[0][0];
        let radius = if heavy { 621. } else { 490. };
        for (x, l, r, c) in [
            (a, 58., radius, STEEL),
            (a + 11., 31., radius + 12., WEATHERED),
        ] {
            p.rod(vec3(x, 0., 0.), vec3(x + l, 0., 0.), r, c);
        }
    }
    // Follow the sloped roof with a fitted wear plate. The gasket and
    // separate lip keep a dark contact line at grazing angles.
    if !light {
        let i = if matches!(kind, Aegis | Vanguard | Arbalest) {
            1
        } else {
            2
        };
        let [x0, _, h0, z0] = profile[i];
        let [x1, _, h1, z1] = profile[i + 1];
        let rise = (h1 - h0).atan2(x1 - x0);
        let w = 0.44 * (x1 - x0).hypot(h1 - h0);
        let deep = 0.62 * z0.min(z1);
        let start = p.vertices.len();
        panel(&mut p, vec3(0., 5., 0.), vec3(w, 9., deep), 5., BLUED);
        panel(
            &mut p,
            vec3(0., 15., 0.),
            vec3(w - 7., 12., deep - 8.),
            8.,
            if crown { CERAMIC } else { EDGE },
        );
        for s in [-1., 1.] {
            for end in [-1., 1.] {
                let pin = vec3(s * w * 0.53, 26., end * deep * 0.68);
                p.rod(pin, pin + Vec3::Y * 6., 11., BLUED);
            }
        }
        fit(
            &mut p,
            start,
            vec3((x0 + x1) * 0.5, (h0 + h1) * 0.5, 0.),
            Quat::from_rotation_z(rise),
        );
    }
    if kind == Arbalest {
        // Gold-edged exhaust aperture in the swept tip.
        for (x, h, d, c) in [
            (706., 149., 269., BLUED),
            (719., 121., 215., BRASS),
            (730., 91., 183., INK),
        ] {
            let start = p.vertices.len();
            panel(&mut p, Vec3::ZERO, vec3(d, h, 12.), 9., c);
            fit(
                &mut p,
                start,
                vec3(x, 289., 0.),
                Quat::from_rotation_y(TAU * 0.25),
            );
        }
    }
    if kind == Arbalest {
        fit(&mut p, 0, Vec3::ZERO, Quat::from_rotation_z(-0.225));
    }
    if left {
        for v in &mut p.vertices {
            v.position[0] *= -1.;
            v.normal[0] *= -1.;
            v.outline_normal[0] *= -1.;
        }
        for tri in p.indices.as_chunks_mut::<3>().0 {
            tri.swap(1, 2);
        }
    }
    enamel(p, crown)
}

#[test]
fn armor_profiles_match_each_side_and_keep_the_scout_hinges_clear() {
    let mut widths = Vec::new();
    for kind in FrameModelKind::ROSTER_ALL {
        let right = pauldron(kind, false);
        let left = pauldron(kind, true);
        let width = right
            .vertices
            .iter()
            .map(|v| v.position[0])
            .fold(0_f32, f32::max);
        assert!(!widths.contains(&(width as i32)));
        widths.push(width as i32);
        match kind.role() {
            FrameRole::Recon => assert!(width < 380.),
            FrameRole::Breacher => assert!(width > 735.),
            _ => assert!((440.0..830.).contains(&width)),
        }
        assert_eq!(left.vertices.len(), right.vertices.len());
        for (a, b) in left.vertices.iter().zip(&right.vertices) {
            assert_eq!(a.position, [-b.position[0], b.position[1], b.position[2]]);
            assert!(Vec3::from_array(a.normal).is_normalized());
        }
    }
}
