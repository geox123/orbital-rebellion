//! Uncovered faces and swept short hair as in the direct-lineage sheet.
//! Ring offsets describe the chin protrusion, jaw angle and cranial vault.
use super::*;

const HEAD: [[f32; 4]; 22] = [
    [3.5, 2.1, 2.8, -4.4],
    [4., 2.95, 4.4, -3.72],
    [4.7, 3.91, 5.6, -2.91],
    [5.7, 4.95, 7., -1.5],
    [6.6, 5.43, 7.45, -0.64],
    [7.6, 5.92, 7.92, -0.69],
    [8.3, 6.13, 8.17, -0.59],
    [9., 6.43, 8.33, -0.4],
    [9.8, 6.97, 8.5, -0.24],
    [10.5, 7.05, 8.75, -0.13],
    [11.25, 7.31, 9.06, 0.],
    [12.6, 7.61, 9.37, 0.11],
    [13.3, 7.53, 9.3, 0.24],
    [14.1, 7.41, 9.23, 0.25],
    [14.8, 7.41, 9.31, 0.19],
    [15.7, 7.36, 9.54, 0.1],
    [16.7, 7.4, 9.59, 0.25],
    [18.9, 7.58, 9.63, 0.44],
    [21., 7.32, 9.02, 0.47],
    [23.1, 6.4, 7.54, 0.55],
    [24.8, 4.1, 5.3, 0.69],
    [25.6, 1.2, 2.1, 0.62],
];

fn bump(x: f32, y: f32) -> f32 {
    (-x * x - y * y).exp()
}

fn face(i: usize, theta: f32) -> V {
    let [y, rx, rz, z0] = HEAD[i];
    // Spend more samples across the nose and mouth than around the back.
    let (s, c) = (theta - 0.48 * theta.sin()).sin_cos();
    let x = s * rx;
    let a = x.abs();
    let cheek = 0.49 * bump((a - 4.35) / 2.3, (y - 12.35) / 1.2);
    let socket = 0.57 * bump((a - 3.1) / 1.7, (y - 14.04) / 0.83);
    let ridge = 0.62 * bump((a - 2.81) / 2.3, (y - 15.67) / 0.72);
    let nose = 1.5 * bump(x / 0.92, (y - 12.7) / 2.9)
        + 1.74 * bump(x / 1.18, (y - 10.72) / 0.84)
        + 1.04 * bump((a - 1.13) / 0.66, (y - 10.44) / 0.49);
    let lip = 0.58 * bump(x / 2.6, (y - 8.23) / 1.3);
    let z = z0 - rz * c - (cheek + ridge - socket + nose + lip) * c.max(0.);
    V::new(x, y, z)
}

impl Builder {
    fn skin(&mut self, at: V, radii: V, color: Color) {
        let start = self.mesh.vertices.len();
        self.oval(at, radii, color);
        for v in &mut self.mesh.vertices[start..] {
            v.material_id = 0;
        }
    }

    pub(super) fn portrait(&mut self, militia: bool, pilot: bool, variant: usize) -> Part {
        let skin = [
            [0.64, 0.331, 0.19, 1.],
            [0.46, 0.222, 0.119, 1.],
            [0.253, 0.109, 0.058, 1.],
            [0.56, 0.283, 0.162, 1.],
        ][variant];
        let hair = [
            [0.061, 0.028, 0.016, 1.],
            [0.048, 0.021, 0.01, 1.],
            [0.023, 0.016, 0.014, 1.],
            [0.08, 0.039, 0.023, 1.],
        ][variant];
        self.cloth(
            V::ZERO,
            &[[-4., 6.4, 6.8, 0.], [4., 5.4, 6., 0.], [11., 6., 6., 0.]],
            shade(skin, 0.57),
            0.,
        );
        if self.near {
            let first = self.mesh.vertices.len();
            self.surface(HEAD.len(), 48, skin, face);
            for v in &mut self.mesh.vertices[first..] {
                let [x, y, z] = v.position;
                let a = x.abs();
                let eye = bump((a - 3.04) / 2.4, (y - 14.2) / 1.32);
                let temple = bump((a - 6.2) / 1.6, (y - 15.8) / 2.8);
                let beard_line = 7.74 + 0.76 * a;
                let stubble =
                    ((beard_line - y) * 0.53).clamp(0., 1.) * if militia { 0.37 } else { 0.13 };
                let blush = bump((a - 4.) / 2.4, (y - 11.4) / 2.2);
                let mut col = shade(
                    skin,
                    1. - 0.49 * eye
                        - 0.2 * temple
                        - stubble
                        - 0.17 * bump(x / 2., (y - 9.8) / 0.59),
                );
                col[0] *= 1. + blush * 0.119;
                col[2] += stubble * 0.044;
                v.color = if z > 4. { shade(col, 0.76) } else { col };
                v.material_id = 0;
            }
            let lips = [skin[0] * 0.76, skin[1] * 0.52, skin[2] * 0.58, 1.];
            self.skin(V::new(0., 8.2, -9.), V::new(2.36, 0.51, 0.48), lips);
            self.skin(
                V::new(0., 7.97, -9.14),
                V::new(2.05, 0.31, 0.37),
                shade(lips, 1.25),
            );
            self.skin(
                V::new(0., 8.22, -9.38),
                V::new(2.26, 0.096, 0.17),
                shade(lips, 0.26),
            );
            for s in [-1., 1.] {
                self.skin(
                    V::new(s * 0.9, 10.22, -10.14),
                    V::new(0.42, 0.18, 0.22),
                    shade(skin, 0.22),
                );
                // Hooded eyelids, recessed sclera, dark irises and a small catchlight.
                let eye = V::new(s * 3.03, 14.09, -7.91);
                self.skin(eye, V::new(1.65, 0.71, 0.78), shade(skin, 0.57));
                self.skin(
                    eye + V::new(0., 0., -0.311),
                    V::new(1.27, 0.374, 0.56),
                    [0.365, 0.312, 0.243, 1.],
                );
                let iris = eye + V::new(-s * 0.076, 0.04, -0.86);
                self.skin(iris, V::new(0.455, 0.443, 0.117), [0.056, 0.038, 0.025, 1.]);
                self.skin(iris - V::Z * 0.073, V::new(0.259, 0.26, 0.079), INK);
                self.skin(iris + V::new(-0.13, 0.127, -0.148), V::splat(0.072), LINEN);
                self.rod(
                    eye + V::new(-s * 0.88, 0.21, -0.54),
                    eye + V::new(s * 0.93, 0.34, -0.65),
                    0.094,
                    shade(hair, 0.7),
                );
                let brow = V::new(3.6 * s, 15.99, -8.9);
                self.rod(V::new(1.25 * s, 15.36, -9.89), brow, 0.341, hair);
                self.rod(brow, V::new(5.91 * s, 15.9, -6.5), 0.264, hair);
                let ear = V::new(s * 7.49, 12.43, 0.31);
                self.skin(ear, V::new(1.26, 2.71, 1.52), shade(skin, 0.91));
                self.skin(
                    ear + V::new(s * 0.83, 0.16, -0.19),
                    V::new(0.47, 1.76, 0.97),
                    shade(lips, 0.78),
                );
                self.skin(
                    ear + V::new(s * 0.97, -0.37, -0.83),
                    V::new(0.49, 0.79, 0.46),
                    skin,
                );
            }
        } else {
            self.cloth(
                V::ZERO,
                &[HEAD[1], HEAD[4], HEAD[11], HEAD[17], HEAD[20]],
                skin,
                0.,
            );
            if self.mid {
                self.oval(V::new(0., 11.84, -9.), V::new(1.3, 2., 1.65), skin);
                for s in [-1., 1.] {
                    self.rod(
                        V::new(s * 1.52, 15.1, -9.23),
                        V::new(s * 5., 15.68, -6.89),
                        0.47,
                        hair,
                    );
                }
            }
        }

        // A tapered short cut follows the temples, rising above the ears.
        // Uneven ridges sweep back across the crown rather than forming a cap.
        let close = self.near;
        let volume = if militia || pilot { 1. } else { 0.7 };
        let start = self.mesh.vertices.len();
        self.surface(7, if close { 40 } else { 10 }, hair, |i, t| {
            let (s, c) = t.sin_cos();
            let hairline =
                12.5 + 7.02 * c + 1.47 * bump((c - 0.08) / 0.19, 0.) + 0.56 * (t * 4.).cos();
            let y = [
                hairline,
                hairline + 1.,
                hairline * 0.41 + 13.1,
                22.1,
                24.1,
                25.95,
                26.58,
            ][i];
            let curl = if close {
                volume * (0.25 * (t * 11. + y * 0.44).sin() + 0.17 * (t * 18. - 0.24 * y).cos())
            } else {
                0.
            };
            let radius = [1., 1.035, 1.034, 1.013, 0.85, 0.55, 0.081][i];
            let x = (7.68 + curl) * radius * s - 0.83 * volume * (i as f32 / 6.);
            V::new(
                x,
                y + curl + 0.56 * volume * s,
                0.47 - (9.87 + curl) * c * radius,
            )
        });
        for v in &mut self.mesh.vertices[start..] {
            let [x, y, z] = v.position;
            v.color = shade(
                hair,
                0.77 + 0.3 * (y * 0.8 + x * 3.58 + z * 0.39).sin() + 0.25 * (y / 26.).powi(2),
            );
        }
        if self.near {
            for s in [-1., 1.] {
                self.rod(
                    V::new(s * 7.51, 16.5, -1.96),
                    V::new(s * 7.15, 11.89, -2.55),
                    0.7,
                    hair,
                );
            }
            // A small comms earpiece leaves the rest of the face unobstructed.
            self.rod(
                V::new(-7.93, 12.47, 0.),
                V::new(-9.15, 12.45, 0.),
                1.28,
                INK,
            );
            self.rod(
                V::new(-9.12, 12.46, 0.),
                V::new(-9.22, 12.46, 0.),
                0.69,
                STEEL,
            );
            if pilot {
                self.rod(
                    V::new(-9.12, 12.46, 0.),
                    V::new(-8.17, 7.78, -6.31),
                    0.21,
                    BLUED,
                );
                self.rod(
                    V::new(-8.17, 7.78, -6.31),
                    V::new(-4., 7.69, -9.32),
                    0.21,
                    BLUED,
                );
                self.oval(V::new(-3.8, 7.69, -9.32), V::new(1.2, 0.63, 0.68), INK);
            }
        }
        self.take()
    }
}
