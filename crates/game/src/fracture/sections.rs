//! Cut the authored surfaces once at load. Preserve the actual window frames,
//! ironwork and roof timbers on each fragment, including interpolated UVs.
use super::{SceneVertex, Vec3};
use std::collections::BTreeMap;

pub(super) struct Section {
    pub center: Vec3,
    pub half: Vec3,
    pub vertices: Vec<SceneVertex>,
    pub substance: Option<super::shards::Substance>,
    pub bonds: Vec<super::shards::Chip>,
}

#[derive(Default)]
struct Partition(BTreeMap<[i32; 3], Vec<SceneVertex>>);

pub(super) fn intersect(a: SceneVertex, b: SceneVertex, t: f32) -> SceneVertex {
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    let mut v = a;
    for k in 0..3 {
        v.position[k] = lerp(a.position[k], b.position[k]);
        v.normal[k] = lerp(a.normal[k], b.normal[k]);
    }

    for k in 0..2 {
        v.uv[k] = lerp(a.uv[k], b.uv[k]);
    }
    for k in 0..4 {
        v.color[k] = lerp(a.color[k], b.color[k]);
    }
    v
}

impl Partition {
    fn split(
        &mut self,
        polygon: &[SceneVertex],
        axis: usize,
        mut key: [i32; 3],
        span: Vec3,
        offset: Vec3,
    ) {
        if polygon.len() < 3 {
            return;
        }
        if axis == 3 {
            let dst = self.0.entry(key).or_default();
            for ab in polygon[1..].windows(2) {
                let [a, b, c] = [polygon[0], ab[0], ab[1]];
                let p = Vec3::from(a.position);
                if (Vec3::from(b.position) - p)
                    .cross(Vec3::from(c.position) - p)
                    .length_squared()
                    > 1e-12
                {
                    dst.extend([a, b, c]);
                }
            }
            return;
        }
        // Cut across courses first, then alternate the vertical joints in
        // successive courses. Project the same plane across every material
        // so the faces of the sash, brick and lintel still meet at rest.
        let dim = [1, 0, 2][axis];
        let stagger = if dim == 0 {
            (key[1].rem_euclid(2) as f32 - 0.5) * span.x * 0.43
        } else {
            0.
        };
        // Independent joints per course. Keep every plane strictly ordered
        // so a cut shared by two adjacent cells recomputes identically.
        let salt = (if dim == 1 { 0 } else { key[1] as u32 }).wrapping_mul(0x245b8b7d)
            ^ (if dim == 2 { key[0] as u32 } else { 0 }).wrapping_mul(0x6d2b79f5)
            ^ dim as u32;
        let mut random = super::Noise(salt);
        let slope = if dim == 1 {
            0.
        } else {
            (random.sample() - 0.5) * 0.56
        };
        let project = |v: &SceneVertex| v.position[dim] + slope * v.position[1];
        let base = offset[dim] + stagger;
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for p in polygon {
            lo = lo.min(project(p));
            hi = hi.max(project(p));
        }
        let joint = |i: i32| {
            let mut noise = super::Noise(salt ^ (i as u32).wrapping_mul(0x85ebca6b));
            let jitter = (noise.sample() - 0.5) * if dim == 1 { 0.47 } else { 0.61 };
            let at = (i as f32 + jitter) * span[dim] + base;
            if dim == 1 && span.y < 1. {
                (at / 0.143).round() * 0.143
            } else {
                at
            }
        };
        let mut cell = ((lo - base) / span[dim]).floor() as i32;
        while joint(cell) > lo + 0.001 {
            cell -= 1;
        }
        while joint(cell + 1) <= lo + 0.001 {
            cell += 1;
        }
        key[dim] = cell;
        let d = joint(cell + 1);
        if hi <= d + 0.001 {
            self.split(polygon, axis + 1, key, span, offset);
            return;
        }
        let (mut left, mut right) = (Vec::with_capacity(7), Vec::with_capacity(7));
        let mut a = polygon[polygon.len() - 1];
        for &b in polygon {
            let (da, db) = (project(&a) - d, project(&b) - d);
            if (da < 0.) != (db < 0.) {
                let cut = intersect(a, b, da / (da - db));
                left.push(cut);
                right.push(cut);
            }
            if db < 0. {
                left.push(b)
            } else {
                right.push(b)
            }
            a = b;
        }
        self.split(&left, axis + 1, key, span, offset);
        self.split(&right, axis, key, span, offset);
    }
}

/// Align cuts with bays. Taller sections keep the bridge trusses recognizable.
pub(super) fn cut(name: &str, verts: &[SceneVertex], indices: &[u32]) -> Vec<Section> {
    let (span, offset) = match name {
        n if n.starts_with("BreachHouse") => {
            (Vec3::new(1.22, 1.23, 1.71), Vec3::new(9.08, -0.09, 9.24))
        }
        n if n.starts_with("BridgeDeck") => {
            (Vec3::new(2.21, 1.65, 1.63), Vec3::new(-34.9, 0.58, 0.13))
        }
        _ => (Vec3::new(0.93, 0.72, 2.52), Vec3::new(1.2, -0.06, -10.74)),
    };
    let mut cells = Partition::default();
    for tri in indices.as_chunks::<3>().0 {
        let face = [
            verts[tri[0] as usize],
            verts[tri[1] as usize],
            verts[tri[2] as usize],
        ];
        cells.split(&face, 0, [0; 3], span, offset);
    }
    cells
        .0
        .into_values()
        .filter_map(|mut vertices| {
            if vertices.is_empty() {
                return None;
            }
            let substance = super::shards::substance(&vertices);
            super::volume::close(&mut vertices, name.starts_with("Foundry"));
            let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for v in &vertices {
                let pos = Vec3::from(v.position);
                lo = lo.min(pos);
                hi = hi.max(pos);
            }
            let center = (lo + hi) * 0.5;
            let half = (hi - lo) * 0.5;
            for v in &mut vertices {
                v.position = (Vec3::from(v.position) - center).to_array();
            }
            // Keep collision bounds independent of visual seam cleanup.
            super::seams::resolve(&mut vertices);
            let bonds = if substance == Some(super::shards::Substance::FiredClay)
                && half.y > 0.125
                && half.min_element() > 0.056
            {
                let seed = center.x.to_bits().rotate_left(14)
                    ^ center.y.to_bits()
                    ^ center.z.to_bits().rotate_left(9);
                super::shards::bonded(half, seed)
            } else {
                Vec::new()
            };
            Some(Section {
                bonds,
                center,
                half,
                vertices,
                substance,
            })
        })
        .collect()
}
