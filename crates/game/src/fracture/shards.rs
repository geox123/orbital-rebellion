//! Secondary fracture of released sections. Keep a mix of fractured courses,
//! full bricks and spalls, or long tapered boards split parallel to the grain.
//! The same shape data drives the rigid proxies and their weathered surfaces.
use super::{DynamicMeshes, Noise, Quat, SceneVertex, Vec3, volume::DETACHED};
use glam::{Vec2, vec3};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Substance {
    FiredClay,
    Timber,
}

pub(super) fn substance(src: &[SceneVertex]) -> Option<Substance> {
    // Use surface area rather than triangle count (a knob can cost more
    // triangles than a whole pier). Don't replace a complete window or ironwork.
    let mut area = [0.; 3];
    for tri in src.as_chunks::<3>().0 {
        let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(tri[k].position));
        let i = match tri[0].material_id {
            1 => 0,
            3 | 22 => 1,
            _ => 2,
        };
        area[i] += (b - a).cross(c - a).length();
    }
    let total = area.iter().sum::<f32>();
    if total < 0.18 {
        None
    } else if area[0] > total * 0.34 {
        Some(Substance::FiredClay)
    } else if area[1] > total * 0.41 {
        Some(Substance::Timber)
    } else {
        None
    }
}

#[derive(Clone, Copy)]
pub(super) struct Chip {
    pub kind: Substance,
    pub offset: Vec3,
    pub half: Vec3,
    pub basis: Quat,
    pub seed: u32,
}

pub(super) fn split(half: Vec3, kind: Substance, seed: u32) -> Vec<Chip> {
    let mut noise = Noise(seed);
    let mut chips = Vec::new();
    let brick = kind == Substance::FiredClay;
    // Keep mortar beds level in the parent frame. Boards follow their
    // longest dimension, even on tall door jambs and transverse joists.
    let basis = if !brick && half.y > half.x.max(half.z) {
        Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)
    } else if half.z > half.x {
        Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)
    } else {
        Quat::IDENTITY
    };
    let span = (basis.inverse() * half).abs() * 2.;
    let ny = if brick {
        (span.y / 0.143).round().clamp(1., 6.) as usize
    } else {
        (span.y / 0.18).ceil().clamp(1., 5.) as usize
    };
    let nz = if brick {
        if span.z > 0.43 { 2 } else { 1 }
    } else {
        (span.z / 0.21).ceil().clamp(1., 3.) as usize
    };
    for k in 0..nz {
        let depth = span.z / nz as f32;
        let z = depth * (k as f32 + 0.5) - span.z * 0.5;
        let mut y = -span.y * 0.5;
        for row in 0..ny {
            let mut height = (span.y * 0.5 - y) / (ny - row) as f32;
            if !brick && row + 1 < ny {
                height *= 0.62 + noise.sample() * 0.68;
            }
            let mut x = -span.x * 0.5;
            let mut index = 0;
            // Match the 318 mm module in the mortar shader.
            let length = if brick { 318. / 1000. } else { span.x };
            while x < span.x * 0.5 - 0.01 {
                let remaining = span.x * 0.5 - x;
                let mut width = if brick && index == 0 && (row + k) % 2 == 1 {
                    length * 0.5
                } else if brick && noise.sample() < 0.22 {
                    length * 2.
                } else if !brick && index == 0 && length > 0.92 && noise.sample() < 0.49 {
                    length * (0.25 + noise.sample() * 0.46)
                } else {
                    length
                };
                if remaining - width < 0.087 || index >= 4 {
                    width = remaining;
                }
                // The two outer leaves break away separately from the
                // crumbling fill of a deep wall.
                let thickness = if brick {
                    depth.min(0.19 + 0.075 * noise.sample())
                } else {
                    depth
                };
                let h = vec3(width, height, thickness) * 0.48;
                let local = vec3(
                    x + width * 0.5,
                    y + height * 0.5,
                    z + z.signum() * (depth - thickness) * 0.37,
                );
                chips.push(Chip {
                    kind,
                    offset: basis * local,
                    half: h,
                    basis,
                    seed: noise.0.wrapping_add(37),
                });
                noise.sample();
                x += width;
                index += 1;
            }
            y += height;
        }
    }
    chips
}

/// Unbroken bonds continue to move together. Chip the corners off the
/// outside courses to expose an irregular stair-step edge. A single
/// collision proxy carries the cluster, irrespective of particle level.
pub(super) fn bonded(half: Vec3, seed: u32) -> Vec<Chip> {
    let mut group = split(half, Substance::FiredClay, seed);
    let mut noise = Noise(seed);
    group.retain_mut(|chip| {
        let local = chip.basis.inverse() * chip.offset;
        let radius = (chip.basis.inverse() * half).abs();
        let edge = local.x.abs() + chip.half.x > radius.x - 0.052;
        if edge && local.y.abs() > radius.y * 0.39 && noise.sample() < 0.38 {
            return false;
        }
        let depth = if radius.z > 0.215 {
            radius.z * 0.5
        } else {
            radius.z
        };
        chip.half.z = depth * (0.82 + noise.sample() * 0.16);
        chip.offset = chip.basis
            * vec3(
                local.x,
                local.y,
                if radius.z > 0.215 {
                    local.z.signum() * depth
                } else {
                    0.
                },
            );
        if edge {
            chip.half.x *= 0.59 + noise.sample() * 0.37;
        }
        true
    });
    group
}

struct Mesh<'a> {
    out: &'a mut DynamicMeshes,
    center: Vec3,
    rot: Quat,
}

impl Mesh<'_> {
    fn face(&mut self, polygon: &[Vec3], color: Vec3, mat: u32) {
        let normal = (polygon[1] - polygon[0])
            .cross(polygon[2] - polygon[0])
            .normalize_or(Vec3::Y);
        let n = (self.rot * normal).to_array();
        let start = self.out.outlined_verts.len() as u32;
        for &v in polygon {
            let uv = if normal.y.abs() > 0.65 {
                Vec2::new(v.x, v.z)
            } else if normal.x.abs() > 0.65 {
                Vec2::new(v.z, v.y)
            } else {
                Vec2::new(v.x, v.y)
            };
            self.out.outlined_verts.push(SceneVertex {
                position: (self.center + self.rot * v).to_array(),
                normal: n,
                outline_normal: n,
                color: color.extend(1.).to_array(),
                uv: uv.to_array(),
                material_id: DETACHED | mat,
            });
        }
        for k in 2..polygon.len() as u32 {
            self.out
                .outlined_indices
                .extend([start, start + k - 1, start + k]);
        }
    }
}

impl Chip {
    pub fn draw(&self, out: &mut DynamicMeshes, center: Vec3, rot: Quat) {
        let mut mesh = Mesh { out, center, rot };
        let mut rng = Noise(self.seed);
        let h = self.half;
        if self.kind == Substance::FiredClay {
            // Clip the four corners by different amounts. Small chips
            // expose a brighter clay core. Larger pairs retain mortar.
            let c = vec3(
                0.224,
                0.067 + 0.038 * rng.sample(),
                0.032 + 0.015 * rng.sample(),
            ) * (0.46 + 0.81 * rng.sample());
            let mut ring = [Vec3::ZERO; 8];
            for (i, (x, z)) in [(-1., -1.), (-1., 1.), (1., 1.), (1., -1.)]
                .into_iter()
                .enumerate()
            {
                let cut = h.x.min(h.z) * (0.11 + 0.64 * rng.sample().powi(2));
                let a = vec3(x * (h.x - cut), 0., z * h.z);
                let b = vec3(x * h.x, 0., z * (h.z - cut * (0.5 + rng.sample() * 0.53)));
                [ring[i * 2], ring[i * 2 + 1]] = if i % 2 == 0 { [a, b] } else { [b, a] };
            }
            let top = ring.map(|p| p * 0.943 + Vec3::Y * h.y);
            let base = ring.map(|p| p - Vec3::Y * h.y);
            let mut bottom = base;
            bottom.reverse();
            let mortar = if rng.sample() < 0.3 {
                vec3(0.219, 0.174, 0.131)
            } else {
                c * 0.78
            };
            mesh.face(&top, mortar, 0);
            mesh.face(&bottom, c * 0.64, 0);
            for i in 0..8 {
                let j = (i + 1) % 8;
                let pair = h.x > 0.238 && i % 2 == 1;
                mesh.face(
                    &[base[i], base[j], top[j], top[i]],
                    if i % 2 == 0 { c * 1.31 } else { c },
                    if pair { 44 } else { 0 },
                );
            }
        } else {
            // Separate lengths on each fibre make a torn fan of points
            // instead of a clean diagonal end. Two thin tapered faces meet
            // at each tooth so they still read in silhouette from below.
            let c = vec3(0.29, 0.144, 0.058) * (0.49 + 0.81 * rng.sample());
            let raw = vec3(0.412, 0.226, 0.102) * (0.78 + 0.31 * rng.sample());
            let tips = if h.z > 0.062 {
                4 + (self.seed % 4)
            } else {
                2 + (self.seed % 2)
            };
            let tear = 0.22 + 0.49 * rng.sample();
            let mut prev = None;
            for i in 0..=tips {
                let t = 2. * i as f32 / tips as f32 - 1.;
                let lo = -h.x * (0.97 - tear * rng.sample().powi(2));
                let hi = h.x * (0.99 - (0.92 - tear * 0.57) * rng.sample().powi(2));
                let z = t * h.z;
                let edge = [
                    vec3(lo, -h.y, z),
                    vec3(hi * 0.91, -h.y, z),
                    vec3(hi, h.y, z),
                    vec3(lo * 0.89, h.y, z),
                ];
                if let Some(last) = prev {
                    let last: [Vec3; 4] = last;
                    for k in 0..4 {
                        let j = (k + 1) % 4;
                        let tint = if k % 2 == 0 { c } else { raw };
                        mesh.face(&[last[k], last[j], edge[j], edge[k]], tint, 45);
                    }
                } else {
                    mesh.face(&[edge[3], edge[2], edge[1], edge[0]], c, 45);
                }
                if i == tips {
                    mesh.face(&edge, c, 45);
                }
                prev = Some(edge);
            }
        }
    }
}

#[test]
fn bonds_stagger_and_teeth_form_closed_finite_shapes() {
    for kind in [Substance::FiredClay, Substance::Timber] {
        let v = split(vec3(0.53, 0.36, 0.11), kind, 439);
        let mut out = DynamicMeshes::default();
        assert!(v.len() > 2 && v.len() <= 60);
        if kind == Substance::FiredClay {
            assert!(v.iter().any(|p| (p.half.x - 0.153).abs() < 0.01));
            assert!(v.iter().any(|p| p.half.x < 0.09));
        }
        for chip in v {
            chip.draw(&mut out, chip.offset, chip.basis);
        }
        for tri in out.outlined_indices.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|i| &out.outlined_verts[tri[i] as usize]);
            let p = Vec3::from(a.position);
            let area = (Vec3::from(b.position) - p).cross(Vec3::from(c.position) - p);
            assert!(area.dot(Vec3::from(a.normal)) > 0.);
        }
    }
}
