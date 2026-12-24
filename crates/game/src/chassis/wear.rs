//! Bake local relief before cutting the skin into its moving sockets. The
//! response stays fixed to a vertex through animation, grafts and debris.
use crate::rig::Skin;
use glam::Vec3;
use std::collections::HashMap;

#[derive(Default, Clone, Copy)]
struct Crease {
    normal: Vec3,
    raised: f32,
    recessed: f32,
}

impl Crease {
    fn sample(&mut self, to_neighbor: Vec3) {
        let len2 = to_neighbor.length_squared();
        // Ignore degenerate triangles and the stray bridges in automatic skins.
        if !(1e-8..0.36).contains(&len2) {
            return;
        }
        let depth = self.normal.dot(to_neighbor) / len2.sqrt();
        self.raised = self.raised.max(-depth);
        self.recessed = self.recessed.max(depth);
    }

    fn mask(&self) -> f32 {
        // Signed bend, biased for a color channel. Weight the deeper side of a crease.
        (0.5 + 0.76 * (self.raised - self.recessed)).clamp(0., 1.)
    }
}

pub(super) fn curvature(skin: &Skin) -> Vec<f32> {
    // Weld UV splits within a tenth of a millimetre for this calculation
    // only. The underlying normals, UV islands and skin weights stay intact.
    let mut weld = HashMap::with_capacity(skin.vertices.len());
    let mut creases = Vec::<Crease>::with_capacity(skin.vertices.len());
    let mut keys = Vec::with_capacity(skin.vertices.len());
    for vertex in &skin.vertices {
        let pos = (vertex.position * 10_000.).round().as_ivec3();
        let k = *weld.entry(pos).or_insert_with(|| {
            creases.push(Crease::default());
            creases.len() - 1
        });
        creases[k].normal += vertex.normal;
        keys.push(k);
    }
    for c in &mut creases {
        c.normal = c.normal.normalize_or_zero();
    }
    for tri in skin.indices.as_chunks::<3>().0 {
        for side in 0..3 {
            let i = tri[side] as usize;
            let j = tri[(side + 1) % 3] as usize;
            let delta = skin.vertices[j].position - skin.vertices[i].position;
            creases[keys[i]].sample(delta);
            creases[keys[j]].sample(-delta);
        }
    }
    keys.into_iter().map(|k| creases[k].mask()).collect()
}

#[test]
fn convex_lips_and_recesses_keep_opposite_signs() {
    let mut c = Crease {
        normal: Vec3::Y,
        ..Default::default()
    };
    for d in [Vec3::ZERO, Vec3::X * 0.1, Vec3::Y * 1.5] {
        c.sample(d);
    }
    assert_eq!(c.mask(), 0.5);
    let mut groove = c;
    c.sample(Vec3::new(0.1, -0.07, 0.));
    groove.sample(Vec3::new(0.1, 0.07, 0.));
    assert!(c.mask() > 0.9 && groove.mask() < 0.1);
}
