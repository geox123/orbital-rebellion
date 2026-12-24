//! Attach the same wind field to every view that draws vegetation.
use orbital_rebellion_engine::{SceneMesh, SceneVertex};
use std::collections::{HashMap, HashSet};

pub(super) fn shader(mut source: String) -> String {
    source.push('\n');
    source.push_str(include_str!("../../../../assets/shaders/wind.wgsl"));
    source
}

/// The two triangles at the waist of a blade can belong to different
/// materials. Weld their rest positions for this measurement only.
#[derive(Default)]
pub(super) struct Vegetation<'a> {
    crowns: HashSet<&'a str>,
    heights: HashMap<[u32; 3], [f32; 2]>,
}

impl<'a> Vegetation<'a> {
    pub(super) fn measure(meshes: &'a [SceneMesh]) -> Self {
        let mut data = Self::default();
        for mesh in meshes {
            match super::lighting::surface_kind(mesh.material_name.as_deref().unwrap_or_default()) {
                10 => {
                    data.crowns.insert(&mesh.name);
                }
                13 => {
                    for tri in mesh.indices.as_chunks::<3>().0 {
                        let p = tri.map(|i| mesh.vertices[i as usize].position);
                        let lo = p[0][1].min(p[1][1]).min(p[2][1]);
                        let hi = p[0][1].max(p[1][1]).max(p[2][1]);
                        for v in p {
                            let range = data.heights.entry(v.map(f32::to_bits)).or_insert([lo, hi]);
                            range[0] = range[0].min(lo);
                            range[1] = range[1].max(hi);
                        }
                    }
                }
                _ => {}
            }
        }
        data
    }

    /// These static meshes use projected textures, leaving their UVs free.
    /// A blade bends more toward its tip, even on a bank below sea level.
    pub(super) fn apply(&self, mesh: &SceneMesh, material: u32, vertices: &mut [SceneVertex]) {
        if material == 13 {
            for v in vertices {
                if let Some(&[lo, hi]) = self.heights.get(&v.position.map(f32::to_bits)) {
                    let height = (v.position[1] - lo) / (hi - lo).max(0.001);
                    v.uv[0] = height * height;
                }
            }
        } else if mesh.material_name.as_deref() == Some("timber_Bark")
            && self.crowns.contains(mesh.name.as_str())
        {
            for v in vertices {
                v.uv[1] = -1.;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;

    fn mesh(node: &str, material: &str, heights: [f32; 3]) -> SceneMesh {
        SceneMesh {
            name: node.into(),
            material_name: Some(material.into()),
            vertices: heights
                .map(|y| SceneVertex {
                    position: [3., y, 5.],
                    ..SceneVertex::zeroed()
                })
                .into(),
            indices: vec![0, 1, 2],
        }
    }

    #[test]
    fn grass_roots_stay_fixed_across_material_boundaries_and_elevations() {
        for floor in [-0.25, 3.] {
            let meshes = [
                mesh("Bank", "blades_Moss", [floor, floor, floor + 0.25]),
                mesh(
                    "Bank",
                    "blades_Fern",
                    [floor + 0.25, floor + 0.25, floor + 0.5],
                ),
            ];
            let wind = Vegetation::measure(&meshes);
            let weights = meshes.each_ref().map(|mesh| {
                let mut vertices = mesh.vertices.clone();
                wind.apply(mesh, 13, &mut vertices);
                vertices.iter().map(|v| v.uv[0]).collect::<Vec<_>>()
            });
            assert_eq!(weights[0], [0., 0., 0.25]);
            assert_eq!(weights[1], [0.25, 0.25, 1.]);
        }
    }

    #[test]
    fn only_bark_in_a_canopy_mesh_follows_the_branches() {
        let meshes = [
            mesh("Maple", "leaves_Oak", [4.; 3]),
            mesh("Maple", "timber_Bark", [4.; 3]),
            mesh("Maple", "timber_oak", [4.; 3]),
            mesh("Post", "timber_Bark", [4.; 3]),
        ];
        let wind = Vegetation::measure(&meshes);
        for (mesh, marker) in meshes[1..].iter().zip([-1., 0., 0.]) {
            let mut vertices = mesh.vertices.clone();
            wind.apply(mesh, 3, &mut vertices);
            assert!(vertices.iter().all(|v| v.uv == [0., marker]));
        }
    }
}
