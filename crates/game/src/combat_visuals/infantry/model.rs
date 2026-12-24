//! Cut each uniform once per level of detail. All measurements are in
//! centimetres around each joint, with +Y up and -Z forward.
use std::{f32::consts::TAU, sync::OnceLock};

use super::super::viewmodel::{BLUED, BRASS, INK, Part, STEEL, WALNUT};
use super::*;
use glam::Vec3 as V;

mod portrait;

const WOOL: Color = [0.025, 0.031, 0.039, 1.];
const WEB: Color = [0.38, 0.28, 0.168, 1.];
const CANVAS: Color = [0.27, 0.198, 0.112, 1.];
const BOOT: Color = [0.057, 0.035, 0.023, 1.];
const LINEN: Color = [0.82, 0.737, 0.563, 1.];
const GLASS: Color = [0.055, 0.86, 1.35, 1.];

struct Builder {
    mesh: Part,
    near: bool,
    mid: bool,
    n: usize,
}

fn shade([r, g, b, a]: Color, s: f32) -> Color {
    [r * s, g * s, b * s, a]
}

fn material(col: Color) -> u32 {
    if col[0].max(col[1]).max(col[2]) > 1. {
        8
    } else if col == BRASS {
        16
    } else if [STEEL, BLUED, INK, IVORY, CRIMSON].contains(&col) {
        15
    } else if col == WALNUT {
        17
    } else {
        18
    }
}

impl Builder {
    fn new(level: usize) -> Self {
        Self {
            mesh: Part::default(),
            near: level == 0,
            mid: level <= 1,
            n: [14, 10, 6][level],
        }
    }

    fn take(&mut self) -> Part {
        std::mem::take(&mut self.mesh)
    }

    // Ribbons and tailor-made shapes follow a ring path. Adjacent rings share
    // vertices and normals, even along the folds and curved seams.
    fn surface(&mut self, rows: usize, n: usize, color: Color, point: impl Fn(usize, f32) -> V) {
        let start = self.mesh.vertices.len();
        let material_id = material(color);
        for i in 0..rows {
            for j in 0..n {
                let theta = TAU * j as f32 / n as f32;
                let p = point(i, theta);
                self.mesh.vertices.push(SceneVertex {
                    position: p.to_array(),
                    normal: [0.; 3],
                    outline_normal: [0.; 3],
                    color,
                    uv: [(p.x + p.z * 0.68) * 0.01, (p.y + p.z * 0.57) * 0.01],
                    material_id,
                });
            }
        }
        for i in 0..rows {
            let row = start + i * n;
            for j in 0..n {
                let j1 = (j + 1) % n;
                let idx = row + j;
                let p = |k: usize| V::from_array(self.mesh.vertices[k].position);
                let along = p(if i == rows - 1 { idx } else { idx + n })
                    - p(if i == 0 { idx } else { idx - n });
                let across = p(row + j1) - p(row + (j + n - 1) % n);
                let normal = along.cross(across).normalize_or(V::Y).to_array();
                let vert = &mut self.mesh.vertices[idx];
                vert.normal = normal;
                vert.outline_normal = normal;
                if i + 1 < rows {
                    let (a, b, d) = (idx as u32, (row + j1) as u32, n as u32);
                    self.mesh
                        .indices
                        .extend_from_slice(&[a, a + d, b + d, a, b + d, b]);
                }
            }
        }
        let top = start + (rows - 1) * n;
        for i in 1..n - 1 {
            self.mesh.indices.extend(
                [start, start + i, start + i + 1, top, top + i + 1, top + i].map(|v| v as u32),
            );
        }
    }

    // [height, width radius, depth radius, forward/back shift]
    fn cloth(&mut self, at: V, rings: &[[f32; 4]], color: Color, fold: f32) {
        let n = self.n;
        self.surface(rings.len(), n, color, |i, t| {
            let [y, x, z, offset] = rings[i];
            let ripple = fold * ((5. * t + y * 0.14).cos() + 0.44 * (3. * t - y * 0.54).sin());
            at + V::new(
                t.sin() * (x + ripple),
                y + 0.72 * ripple,
                offset - t.cos() * (z + ripple),
            )
        });
    }

    fn oval(&mut self, at: V, radii: V, color: Color) {
        let rows = if self.near { 7 } else { 4 };
        self.surface(rows, self.n.min(10), color, |i, t| {
            let (h, r) = ((i as f32 / (rows - 1) as f32 - 0.5) * 3.02).sin_cos();
            at + radii * V::new(r * t.sin(), h, -r * t.cos())
        });
    }
    fn rod(&mut self, a: V, b: V, r: f32, col: Color) {
        let q = Quat::from_rotation_arc(V::Y, (b - a).normalize());
        self.surface(2, self.n.min(8), col, |i, t| {
            (if i == 0 { a } else { b }) + q * V::new(r * t.sin(), 0., -r * t.cos())
        });
    }

    fn strap(&mut self, a: V, b: V, width: f32, depth: f32, col: Color) {
        let delta = b - a;
        let start = self.mesh.vertices.len();
        append_oriented_box(
            &mut self.mesh.vertices,
            &mut self.mesh.indices,
            (a + b) * 0.5,
            Quat::from_rotation_arc(V::Y, delta.normalize()),
            V::new(width, delta.length() * 0.5, depth),
            col,
        );
        for v in &mut self.mesh.vertices[start..] {
            let [x, y, z] = v.position;
            v.uv = [(x + 0.35 * y) * 0.01, (z + y) * 0.01];
            v.material_id = material(col);
        }
    }

    // Soft-edged leather goods. The slight taper at each folded edge catches light.
    fn pouch(&mut self, at: V, size: V, col: Color) {
        self.surface(4, if self.near { 12 } else { 8 }, col, |i, t| {
            let y = [-1., -0.82, 0.78, 1.][i];
            let r = [0.82, 1., 1., 0.79][i];
            let flat = |a: f32| a.signum() * a.abs().powf(0.48);
            at + size * V::new(flat(t.sin()) * r, y, -flat(t.cos()) * r)
        });
    }
}

pub(super) struct Soldier {
    pub torso: Part,
    pub head: Part,
    pub upper: Part,
    pub sleeve: Part,
    pub thigh: Part,
    pub calf: Part,
    pub boot: Part,
    pub tails: [Part; 2],
    pub musket: Part,
}

pub(super) fn field_rifle(militia: bool) -> &'static Part {
    static RIFLES: [OnceLock<Part>; 2] = [const { OnceLock::new() }; 2];
    RIFLES[militia as usize].get_or_init(|| Builder::new(0).weapon(militia))
}

pub(super) fn get(level: usize, militia: bool, pilot: bool, seed: u32) -> &'static Soldier {
    // Share distant silhouettes. At arm's length vary complexions, facial hair
    // and the shade of the issued cloth through three regimental patterns.
    static MODELS: [OnceLock<Soldier>; 24] = [const { OnceLock::new() }; 24];
    let variant = if pilot {
        3
    } else if level == 0 {
        seed as usize % 3
    } else {
        0
    };
    let idx = level * 8 + (if militia { 0 } else { 4 }) + variant;
    MODELS[idx].get_or_init(|| {
        let mut b = Builder::new(level);
        let coat = if militia {
            shade(FIELD, [0.97, 1.07, 0.81, 0.92][variant])
        } else {
            IVORY
        };
        let trim = if militia { LEATHER } else { CRIMSON };
        let pants = if militia {
            [0.145, 0.132, 0.088, 1.]
        } else {
            IVORY
        };
        let torso = b.uniform(militia, coat);
        let head = b.portrait(militia, pilot, variant);
        let (upper, sleeve) = b.arms(coat, trim, militia);
        let (thigh, calf, boot) = b.legs(pants, militia);
        let tails = [-1., 1.].map(|sign| b.tail(sign, coat, trim));
        let musket = b.weapon(militia);
        Soldier {
            torso,
            head,
            upper,
            sleeve,
            thigh,
            calf,
            boot,
            tails,
            musket,
        }
    })
}

impl Builder {
    fn uniform(&mut self, militia: bool, coat: Color) -> Part {
        self.cloth(
            V::ZERO,
            &[
                [-8., 19., 12., 0.],
                [0., 20., 13., 0.],
                [11., 16.7, 12., 0.],
                [16., 17.4, 12.4, 0.],
                [27., 18.5, 13., 0.],
                [39., 21., 14.3, -0.6],
                [45., 22., 13.3, -0.5],
                [49., 20., 11., 0.],
                [52., 14., 8.4, 0.],
                [54., 9., 7., -1.],
            ],
            coat,
            0.52,
        );
        let harness = if militia { LEATHER } else { INK };
        self.cloth(
            V::ZERO,
            &[[6., 19.8, 14., 0.], [12., 19.1, 13.9, 0.]],
            harness,
            0.,
        );
        if militia {
            // A folded olive field scarf rides high at the jaw. The second
            // wrap bunches toward the left shoulder, clear of the rifle stock.
            let scarf = [0.131, 0.133, 0.07, 1.];
            self.cloth(
                V::ZERO,
                &[
                    [46., 12., 12., -2.],
                    [49., 13.9, 13., -2.],
                    [52., 11.6, 12.9, -2.],
                    [53.5, 12.8, 12.8, -1.8],
                    [56., 12.3, 12., -2.],
                    [58.9, 10.1, 11., -2.],
                ],
                scarf,
                0.67,
            );
            self.cloth(
                V::new(-1.7, 0., -0.61),
                &[
                    [48., 12., 13., -2.],
                    [50., 13.2, 13.6, -2.],
                    [53., 12., 13., -1.9],
                ],
                shade(scarf, 1.32),
                0.59,
            );
            if self.mid {
                self.strap(
                    V::new(-9.1, 48., -12.),
                    V::new(8.4, 54., -13.9),
                    2.8,
                    1.8,
                    scarf,
                );
                self.strap(
                    V::new(-6., 47., -14.1),
                    V::new(-4., 40., -15.),
                    3.7,
                    1.25,
                    shade(scarf, 0.84),
                );
            }
        } else {
            self.cloth(
                V::ZERO,
                &[
                    [50., 10.1, 9.7, -2.],
                    [55., 9., 9., -2.],
                    [57., 8.4, 8.8, -2.],
                ],
                WOOL,
                0.09,
            );
            self.cloth(
                V::ZERO,
                &[[51., 10., 10.1, -2.], [54., 9.4, 9.4, -2.]],
                IVORY,
                0.,
            );
        }
        if !self.mid {
            self.strap(
                V::new(11.8, 11., -11.1),
                V::new(-12.3, 48., -12.),
                2.2,
                3.,
                if militia { LEATHER } else { IVORY },
            );
            if militia {
                self.pouch(V::new(0., 31., 15.), V::new(13., 15.8, 6.), CANVAS);
            }
            return self.take();
        }
        // Centre seam and zipped chest pockets. Crown flight suits carry a
        // narrow crimson flash from the kidney panel up to each shoulder.
        self.strap(
            V::new(0., 11., -13.),
            V::new(0., 39., -15.2),
            0.51,
            0.55,
            harness,
        );
        self.strap(
            V::new(0., 39., -15.2),
            V::new(0., 52., -8.),
            0.52,
            0.5,
            harness,
        );
        for s in [-1., 1.] {
            let x = 10. * s;
            if militia {
                self.pouch(
                    V::new(x, 34., -12.45),
                    V::new(6.1, 6.6, 2.4),
                    shade(coat, 0.92),
                );
                self.pouch(V::new(x, 38., -14.45), V::new(6.25, 2., 0.75), coat);
                self.rod(V::new(x, 37.3, -14.6), V::new(x, 37.3, -15.4), 0.68, BOOT);
            } else {
                self.pouch(V::new(x, 39., -13.), V::new(5.2, 1.35, 0.66), BLUED);
                self.rod(
                    V::new(x - 2.7, 39., -13.93),
                    V::new(x + 2.7, 39., -13.93),
                    0.34,
                    STEEL,
                );
                for z in [-1., 1.] {
                    let ribbons = [
                        V::new(11. * s, 10., z * 10.7),
                        V::new(10.6 * s, 26., z * 11.8),
                        V::new(17. * s, 33., z * 9.5),
                        V::new(18.8 * s, 45., z * 6.5),
                    ];
                    for seg in ribbons.windows(2) {
                        self.strap(seg[0], seg[1], 2., 0.98, CRIMSON);
                    }
                }
            }
            // Cartridge pockets and a worn utility belt. The pouches sit
            // wider on the field coat than the flush flight suit clips.
            for z in [-9.7, 9.7] {
                let size = if militia {
                    V::new(5.4, 6., 4.7)
                } else {
                    V::new(4., 4.1, 3.2)
                };
                self.pouch(
                    V::new(15.6 * s, 8., z),
                    size,
                    if militia { LEATHER } else { WOOL },
                );
                if self.near {
                    let z = if militia { z * 1.46 } else { z * 1.31 };
                    self.pouch(
                        V::new(15.6 * s, 10., z),
                        V::new(size.x, 2.5, 1.),
                        if militia { CANVAS } else { BLUED },
                    );
                    self.rod(
                        V::new(15.6 * s, 9., z),
                        V::new(15.6 * s, 9., z * 1.1),
                        0.63,
                        STEEL,
                    );
                }
            }
        }
        let clasp = if militia { STEEL } else { BLUED };
        self.pouch(V::new(0., 9., -14.), V::new(4., 3.1, 1.3), clasp);
        self.pouch(V::new(0., 9., -15.25), V::new(2.6, 1.64, 0.26), INK);
        if militia {
            for s in [-1., 1.] {
                self.pouch(
                    V::new(8.24 * s, 8., -13.42),
                    V::new(3.3, 5.7, 2.35),
                    LEATHER,
                );
                self.pouch(
                    V::new(8.24 * s, 10.4, -15.24),
                    V::new(3.46, 2.67, 0.84),
                    shade(LEATHER, 1.38),
                );
            }
            let straps = [
                V::new(13., 11., -12.1),
                V::new(4.5, 25., -14.8),
                V::new(-3., 35., -16.3),
                V::new(-14., 48., -13.4),
                V::new(-14., 51., -6.),
            ];
            for seg in straps.windows(2) {
                self.strap(seg[0], seg[1], 2.6, 0.81, BOOT);
                if self.near {
                    self.strap(
                        seg[0] - V::Z * 0.62,
                        seg[1] - V::Z * 0.62,
                        2.09,
                        0.56,
                        LEATHER,
                    );
                }
            }
            self.strap(
                V::new(-6., 37., -17.),
                V::new(-10., 42., -16.2),
                3.1,
                0.73,
                STEEL,
            );
            self.strap(
                V::new(-6.6, 37.66, -17.6),
                V::new(-9.3, 41.3, -16.86),
                2.3,
                0.58,
                LEATHER,
            );
            for x in [-14., 14.] {
                self.rod(V::new(x, 49., -7.), V::new(x, 49., 12.), 1.64, LEATHER);
                self.strap(
                    V::new(x, 49., 12.),
                    V::new(x * 0.8, 11., 12.),
                    2.,
                    0.94,
                    LEATHER,
                );
            }
            // Slim signal pack with an antenna and retained map case.
            self.pouch(V::new(0., 30.3, 15.1), V::new(13., 15., 6.), CANVAS);
            self.pouch(V::new(0., 38., 20.), V::new(12.9, 5.7, 2.3), WEB);
            self.pouch(V::new(-11.9, 38., 17.), V::new(4., 9., 3.9), WOOL);
            self.rod(V::new(-12., 44., 17.), V::new(-15., 65., 18.), 0.39, INK);
            for x in [-6., 6.] {
                self.strap(
                    V::new(x, 16., 21.),
                    V::new(x, 43., 21.7),
                    1.24,
                    0.96,
                    LEATHER,
                );
                if self.near {
                    self.pouch(V::new(x, 33., 22.23), V::new(1.9, 1.51, 0.61), STEEL);
                    self.pouch(V::new(x, 22., 22.), V::new(5.1, 4.6, 1.84), CANVAS);
                }
            }
        } else {
            self.pouch(V::new(0., 37., 12.), V::new(11., 10.4, 3.), BLUED);
            self.pouch(V::new(0., 38., 13.7), V::new(10.6, 9.8, 2.6), IVORY);
            self.pouch(V::new(0., 42., 16.1), V::new(8., 1.13, 0.35), CRIMSON);
        }
        self.take()
    }

    fn tail(&mut self, s: f32, coat: Color, trim: Color) -> Part {
        // Each half wraps from the centre vent around its thigh. The wool
        // flares toward the bottom and forms narrow alternating pleats.
        let n = if self.near { 24 } else { 10 };
        let row = |i: usize, t: f32| {
            let u = [1., 0.94, 0.35, 0.][i];
            let a = (t.cos() * 0.5 + 0.5) * 2.27 + 0.04 + 0.054 * u;
            let r = 1. + 0.29 * u + (5. * a).cos() * 0.054 * u;
            let edge = 0.94 * t.sin();
            V::new(
                s * a.sin() * (19. * r + edge),
                5. - 34. * u + 9. * u * (a / 2.3).powi(3),
                a.cos() * (14. * r + edge) + 3. * u,
            )
        };
        self.surface(4, n, coat, |i, t| row(i, t * s));
        if self.mid {
            let edge_a = row(0, 0.);
            let edge_b = row(3, 0.);
            self.rod(edge_a, edge_b, 0.69, trim);
        }
        self.take()
    }

    fn arms(&mut self, coat: Color, trim: Color, militia: bool) -> (Part, Part) {
        self.cloth(
            V::ZERO,
            &[
                [-32.8, 5.5, 5.6, 0.],
                [-28., 6.5, 6., 0.5],
                [-23., 6.1, 6.2, 0.3],
                [-15., 7.3, 7.5, -0.4],
                [-8., 8.3, 8.4, 0.],
                [0., 8.6, 8.1, 0.],
                [4., 6.8, 6.3, 0.],
                [6., 3., 3., 0.],
            ],
            coat,
            0.38,
        );
        if self.mid {
            self.cloth(
                V::ZERO,
                &[
                    [-5., 9., 9.1, 0.],
                    [1., 9.2, 8.7, 0.],
                    [5., 7., 6.8, 0.],
                    [7., 3.2, 3., 0.],
                ],
                if militia { coat } else { trim },
                0.23,
            );
            self.cloth(
                V::ZERO,
                &[[-6., 9., 9., 0.], [-4.6, 9.2, 9.2, 0.]],
                if militia { LEATHER } else { INK },
                0.,
            );
            if militia && self.near {
                for s in [-1., 1.] {
                    self.rod(
                        V::new(s * 6.5, -10., 0.),
                        V::new(s * 8.7, -10., 0.),
                        3.4,
                        LEATHER,
                    );
                    self.rod(
                        V::new(s * 8.62, -10., 0.),
                        V::new(s * 8.84, -10., 0.),
                        2.36,
                        [0.4, 0.075, 0.029, 1.],
                    );
                }
            }
        }
        let upper = self.take();
        self.cloth(
            V::ZERO,
            &[
                [-26., 4.8, 4., 0.],
                [-15., 5.5, 5.8, 0.],
                [-10., 6., 6.7, 0.],
                [-5., 6.5, 6.7, -0.21],
                [-1., 6.5, 6.3, 0.],
                [3., 4., 4., 0.],
            ],
            coat,
            0.38,
        );
        if self.mid {
            self.cloth(
                V::ZERO,
                &[
                    [-27.4, 4.9, 5., 0.],
                    [-26., 5.4, 5.2, 0.],
                    [-18., 6.1, 6., 0.],
                    [-17., 6.7, 6.3, 0.],
                ],
                trim,
                0.22,
            );
            self.cloth(
                V::ZERO,
                &[[-18., 6.6, 6.5, 0.], [-16.5, 6.8, 6.6, 0.]],
                if militia { BOOT } else { STEEL },
                0.,
            );
        }
        (upper, self.take())
    }

    fn legs(&mut self, pants: Color, militia: bool) -> (Part, Part, Part) {
        self.cloth(
            V::ZERO,
            &[
                [-46., 6.3, 6.1, 0.],
                [-42., 7.2, 7.9, -0.65],
                [-39., 7.1, 7.1, 0.],
                [-36., 8.1, 8.3, 0.],
                [-33., 7.9, 7.3, -0.6],
                [-24., 8.4, 9.3, -1.],
                [-14., 9.3, 11., -0.32],
                [-7., 10., 11.8, 0.1],
                [3., 9.4, 10.4, 0.],
            ],
            pants,
            0.48,
        );
        let thigh = self.take();
        self.cloth(
            V::ZERO,
            &[
                [-43., 4.7, 5.2, 0.],
                [-37., 5.1, 6., 0.],
                [-33., 5.8, 6.4, 0.],
                [-31., 5.2, 6.7, 0.],
                [-27., 5.5, 6.7, 0.],
                [-17., 6.8, 8., 0.86],
                [-11., 7.2, 7.8, 0.74],
                [-7., 6.3, 6.9, 0.],
                [-4., 6.5, 6.4, 0.],
                [2., 6.4, 6.6, 0.],
            ],
            if militia { BOOT } else { BLUED },
            0.33,
        );
        if self.mid {
            for (h, x, z) in [(-11., 7.5, 8.8), (-34., 6., 7.1)] {
                self.cloth(
                    V::ZERO,
                    &[[h, x, z, 0.], [h + 3.6, x + 0.4, z + 0.4, 0.]],
                    if militia { LEATHER } else { STEEL },
                    0.05,
                );
            }
            if !militia {
                self.pouch(V::new(0., -3., -6.), V::new(6.4, 7., 3.), IVORY);
            }
            if self.near {
                for i in 0..5 {
                    let y = -30. + i as f32 * 3.4;
                    for s in [-1., 1.] {
                        self.rod(
                            V::new(s * 2.3, y, -6.5),
                            V::new(-s * 2.3, y + 3., -6.58),
                            0.39,
                            WEB,
                        );
                    }
                }
            }
        }
        let calf = self.take();
        self.cloth(
            V::ZERO,
            &[
                [-8.8, 5.9, 14.4, -6.],
                [-6., 6.4, 14.6, -6.],
                [-3.1, 6.1, 14.1, -6.],
                [-1., 5.7, 11.8, -4.],
                [2.5, 5.3, 7.8, -1.],
                [7., 4.9, 6., 0.],
            ],
            BOOT,
            0.17,
        );
        self.cloth(
            V::ZERO,
            &[[-9.5, 6.2, 14.8, -6.], [-7.8, 6.5, 15., -6.]],
            INK,
            0.,
        );
        if self.near {
            self.pouch(V::new(0., -9.2, 3.), V::new(5.1, 0.7, 4.6), WOOL);
            for i in 0..4 {
                let z = -15. + i as f32 * 2.8;
                self.rod(V::new(-4., -9.5, z), V::new(4., -9.5, z), 0.44, WOOL);
            }
        }
        (thigh, calf, self.take())
    }

    fn weapon(&mut self, militia: bool) -> Part {
        let stock = if militia { WALNUT } else { IVORY };
        let light = if militia {
            GLASS
        } else {
            [1.25, 0.049, 0.016, 1.]
        };
        self.pouch(V::new(0., -2.8, -8.), V::new(2.6, 5.6, 9.5), stock);
        self.rod(V::new(0., -2.2, -13.), V::new(0., -1., -28.), 3., stock);
        self.rod(V::new(0., 0., -24.), V::new(0., 0., -102.), 1.65, BLUED);
        self.pouch(V::new(0., -1., -35.), V::new(3.3, 4.4, 10.5), STEEL);
        self.pouch(V::new(0., -2., -56.), V::new(2.8, 3., 16.), stock);
        self.rod(V::new(0., 0., -43.), V::new(0., 0., -68.), 2.24, INK);
        self.pouch(V::new(0., -8., -35.), V::new(2.3, 5.8, 4.), BLUED);
        if self.mid {
            self.pouch(V::new(0., -2.8, 0.7), V::new(2.65, 6., 1.3), BOOT);
            for z in [-29., -43., -69., -79., -94., -99.] {
                self.rod(
                    V::new(0., 0., z + 1.75),
                    V::new(0., 0., z - 1.75),
                    2.45,
                    BRASS,
                );
                self.rod(
                    V::new(0., 0., z + 0.96),
                    V::new(0., 0., z - 0.96),
                    2.52,
                    BLUED,
                );
            }
            self.pouch(V::new(0., 3.7, -34.), V::new(1.5, 0.83, 9.3), INK);
            self.rod(V::new(0., 0., -102.), V::new(0., 0., -102.3), 1.32, INK);
            for s in [-1., 1.] {
                self.pouch(V::new(s * 3.2, -0.7, -37.), V::new(0.43, 2., 6.), BRASS);
                self.rod(
                    V::new(s * 3.8, -0.65, -35.),
                    V::new(s * 3.8, -0.65, -40.),
                    0.61,
                    light,
                );
            }
        }
        // Right forefinger on the guard. The support hand cups the wood
        // underneath, fingers curl around the far side of the handguard.
        self.oval(V::new(2., -5.5, -23.), V::new(4.3, 5., 5.5), BOOT);
        self.oval(V::new(-2., -5.4, -51.), V::new(5.1, 3.8, 6.1), BOOT);
        if self.near {
            for i in 0..4 {
                let y = -3.5 - i as f32 * 1.64;
                self.rod(
                    V::new(3.1, y, -25.),
                    V::new(-1., y - 0.3, -27.),
                    1.12,
                    LEATHER,
                );
                let z = -47.5 - i as f32 * 2.1;
                self.rod(V::new(0.8, -6.8, z), V::new(3.69, -3., z), 1.21, LEATHER);
                self.rod(V::new(3.69, -3., z), V::new(3.43, 0., z), 1.1, LEATHER);
            }
            self.rod(
                V::new(-5.2, -5., -48.),
                V::new(-3.3, 0., -51.6),
                1.57,
                LEATHER,
            );
            self.rod(
                V::new(4., -3., -24.),
                V::new(3.8, -3.8, -31.),
                1.19,
                LEATHER,
            );
        }
        self.take()
    }
}
