// Only a completed fall is immutable. Keep its opaque geometry in draw
// order, independent of dust, water and later impacts at the same site.
use super::{DynamicMeshBuffer, FrameGpuMesh, GpuRenderer, SceneVertex};
use crate::combat_visuals::DynamicMeshes;

pub(super) struct Rubble {
    pub(super) before: u32,
    mesh: Option<FrameGpuMesh>,
}

impl Rubble {
    pub(super) fn freeze(
        device: &wgpu::Device,
        meshes: &mut DynamicMeshes,
        geometry: impl FnOnce(&mut DynamicMeshes),
    ) -> Self {
        // Reuse the last moving frame's scratch space without retaining a CPU copy.
        let mesh = take_geometry(meshes, geometry, |vertices, indices| {
            (!indices.is_empty()).then(|| FrameGpuMesh::upload(device, vertices, indices))
        });
        Self { before: 0, mesh }
    }
}

fn take_geometry<R>(
    meshes: &mut DynamicMeshes,
    geometry: impl FnOnce(&mut DynamicMeshes),
    capture: impl FnOnce(&[SceneVertex], &[u32]) -> R,
) -> R {
    let base = meshes.outlined_verts.len();
    let first = meshes.outlined_indices.len();
    geometry(meshes);
    let indices = &mut meshes.outlined_indices[first..];
    for index in indices.iter_mut() {
        *index -= base as u32;
    }
    let result = capture(&meshes.outlined_verts[base..], indices);
    meshes.outlined_verts.truncate(base);
    meshes.outlined_indices.truncate(first);
    result
}

impl DynamicMeshBuffer {
    fn draw_range(&self, pass: &mut wgpu::RenderPass<'_>, from: u32, to: u32, views: u32) {
        if from < to {
            pass.set_vertex_buffer(0, self.vb.slice(..));
            pass.set_index_buffer(self.ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(from..to, 0, 0..views);
        }
    }
}

impl GpuRenderer {
    pub(super) fn draw_details(&self, pass: &mut wgpu::RenderPass<'_>, mut from: u32, views: u32) {
        pass.set_bind_group(1, &self.identity_object_bg, &[]);
        let batch = &self.dynamic_outlined;
        for rubble in self.cover_ranges.iter().filter_map(|r| r.rubble.as_ref()) {
            let Some(mesh) = &rubble.mesh else { continue };
            debug_assert!((from..=batch.index_count).contains(&rubble.before));
            batch.draw_range(pass, from, rubble.before, views);
            pass.set_vertex_buffer(0, mesh.vb.slice(..));
            pass.set_index_buffer(mesh.ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.index_count, 0, 0..views);
            from = rubble.before;
        }
        batch.draw_range(pass, from, batch.index_count, views);
    }
}

#[test]
fn freezing_preserves_the_dynamic_prefix_and_localizes_indices() {
    use bytemuck::Zeroable;
    let mut meshes = DynamicMeshes::default();
    let mut prefix = SceneVertex::zeroed();
    prefix.material_id = 12;
    meshes.outlined_verts.push(prefix);
    meshes.outlined_indices.extend([0, 0, 0]);
    let mut brick = prefix;
    brick.material_id = 65;
    brick.uv = [0.75, 0.125];
    take_geometry(
        &mut meshes,
        |m| {
            m.outlined_verts.extend([brick; 3]);
            m.outlined_indices.extend([3, 1, 2]);
        },
        |v, i| {
            assert_eq!(i, &[2, 0, 1]);
            assert_eq!(v.len(), 3);
            assert_eq!(v[2].material_id, 65);
            assert_eq!(v[1].uv, brick.uv);
        },
    );
    assert_eq!(meshes.outlined_verts.len(), 1);
    assert_eq!(meshes.outlined_verts[0].material_id, 12);
    assert_eq!(meshes.outlined_indices, [0, 0, 0]);
}
