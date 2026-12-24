//! A cut can pass through several boards or through both skins of a wall.
//! Their new caps then share exactly the same plane. At bake time reserve the
//! painted surfaces first, then keep only the uncovered parts of each cap.
//! Each independently moving section has its own set of reserved faces.
use super::{SceneVertex, Vec3, sections::intersect};

// In metres, small enough to preserve a real step between boards.
const EPS: f32 = 0.00018;

fn point(v: &SceneVertex) -> Vec3 {
    Vec3::from(v.position)
}

struct Face {
    pts: [Vec3; 3],
    normal: Vec3,
    lo: Vec3,
    hi: Vec3,
}

impl Face {
    fn new(src: &[SceneVertex]) -> Self {
        let [a, b, c] = [0, 1, 2].map(|j| point(&src[j]));
        Self {
            pts: [a, b, c],
            normal: (b - a).cross(c - a).normalize_or_zero(),
            lo: a.min(b).min(c),
            hi: a.max(b).max(c),
        }
    }

    fn can_overlap(&self, other: &Self) -> bool {
        self.lo.cmple(other.hi + EPS).all()
            && other.lo.cmple(self.hi + EPS).all()
            && self.normal.dot(other.normal) > 0.99998
            && other
                .pts
                .iter()
                .all(|p| self.normal.dot(*p - self.pts[0]).abs() < EPS)
            && !self.separates(other)
            && !other.separates(self)
    }

    // Adjacent triangles sharing an edge do not need to be re-triangulated.
    fn separates(&self, other: &Self) -> bool {
        (0..3).any(|k| {
            let a = self.pts[k];
            let inward = self.normal.cross(self.pts[(k + 1) % 3] - a);
            other.pts.iter().all(|p| inward.dot(*p - a) <= 0.)
        })
    }

    // Split along the three half-planes in turn. Once a point falls outside
    // one edge, the remaining edges cannot hide it. Keep the resulting convex
    // polygons separate so a hole is never triangulated across.
    fn subtract(&self, mut polygon: Vec<SceneVertex>, kept: &mut Vec<Vec<SceneVertex>>) {
        for k in 0..3 {
            let a = self.pts[k];
            let inward = self
                .normal
                .cross(self.pts[(k + 1) % 3] - a)
                .normalize_or_zero();
            let distance = |v: &SceneVertex| {
                let d = inward.dot(point(v) - a);
                if d.abs() < 0.00001 { 0. } else { d }
            };
            if polygon.iter().all(|v| distance(v) <= 0.) {
                kept.push(polygon);
                return;
            }
            if polygon.iter().all(|v| distance(v) >= 0.) {
                continue;
            }
            let mut inside = Vec::with_capacity(polygon.len() + 1);
            let mut outside = Vec::with_capacity(polygon.len() + 1);
            let mut prev = *polygon.last().unwrap();
            let mut d = distance(&prev);
            for v in polygon {
                let e = distance(&v);
                if d * e < 0. {
                    let q = intersect(prev, v, d / (d - e));
                    inside.push(q);
                    outside.push(q);
                }
                if e >= 0. {
                    inside.push(v);
                }
                if e <= 0. {
                    outside.push(v);
                }
                prev = v;
                d = e;
            }
            if outside.len() >= 3 {
                kept.push(outside);
            }
            if inside.len() < 3 {
                return;
            }
            polygon = inside;
        }
    }
}

pub(super) fn resolve(vertices: &mut Vec<SceneVertex>) {
    // Surface pipeline culls back faces. Opposing cuts must each survive.
    let mut groups: [Vec<Face>; 6] = std::array::from_fn(|_| Vec::new());
    let input = std::mem::take(vertices);
    vertices.reserve(input.len());
    for tri in input.as_chunks::<3>().0 {
        let face = Face::new(tri);
        let n = face.normal;
        let axis = n.abs().max_position();
        let bucket = &mut groups[2 * axis + usize::from(n[axis] < 0.)];
        let mut overlaps = bucket.iter().filter(|f| f.can_overlap(&face)).peekable();
        if overlaps.peek().is_none() {
            vertices.extend_from_slice(tri);
        } else {
            let mut pieces = vec![tri.to_vec()];
            let mut next = Vec::new();
            for cover in overlaps {
                for poly in pieces.drain(..) {
                    cover.subtract(poly, &mut next);
                }
                std::mem::swap(&mut pieces, &mut next);
                if pieces.is_empty() {
                    break;
                }
            }
            for poly in pieces {
                let a = point(&poly[0]);
                for pair in poly[1..].windows(2) {
                    let area = (point(&pair[0]) - a).cross(point(&pair[1]) - a);
                    if area.dot(n) > 1.0e-9 {
                        vertices.extend([poly[0], pair[0], pair[1]]);
                    }
                }
            }
        }
        bucket.push(face);
    }
}

#[test]
fn coplanar_caps_cover_each_point_once_without_changing_uvs_or_other_layers() {
    let rect = |x: f32, z: f32, id: u32| {
        [(0., 0.), (1., 0.), (1., 1.), (0., 0.), (1., 1.), (0., 1.)].map(|(u, v)| SceneVertex {
            position: [u + x, v, z],
            normal: [0., 0., 1.],
            outline_normal: [0., 0., 1.],
            color: [1.; 4],
            uv: [u + x, v],
            material_id: id,
        })
    };
    let mut v = [
        rect(0., 0., 3),
        rect(0.5, 0., 45),
        rect(0., 0., 45),
        rect(0., 0.002, 22),
    ]
    .concat();
    resolve(&mut v);
    let mut area = [0.; 3];
    for tri in v.as_chunks::<3>().0 {
        let [a, b, c] = [0, 1, 2].map(|i| point(&tri[i]));
        let i = match tri[0].material_id {
            3 => 0,
            45 => 1,
            _ => 2,
        };
        area[i] += (b - a).cross(c - a).z * 0.5;
        for p in tri {
            assert_eq!(p.uv, [p.position[0], p.position[1]]);
            if i == 1 {
                assert!(p.position[0] >= 1. - EPS);
            }
        }
    }
    assert_eq!(area, [1., 0.5, 1.]);
}
