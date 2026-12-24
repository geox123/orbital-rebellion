use super::*;
use bytemuck::{Zeroable, cast_slice, cast_slice_mut};

fn batch(ids: &[u32], indices: &[u32]) -> EquipmentBatch {
    let mut batch = EquipmentBatch::default();
    batch
        .vertices
        .extend(ids.iter().map(|&material_id| SceneVertex {
            material_id,
            ..SceneVertex::zeroed()
        }));
    batch.indices.extend_from_slice(indices);
    batch
}

fn staged(mesh: &Outline<'_>, pool: Option<&ThreadPool>) -> (Vec<SceneVertex>, Vec<u32>) {
    let (nv, ni) = mesh.counts();
    let mut vertices = vec![SceneVertex::zeroed(); nv];
    let mut indices = vec![u32::MAX; ni];
    mesh.stage(
        WriteOnly::from_mut(cast_slice_mut(&mut vertices)),
        WriteOnly::from_mut(cast_slice_mut(&mut indices)),
        pool,
    );
    (vertices, indices)
}

#[test]
fn equipment_draws_after_viewmodel_and_before_unchanged_world_suffix() {
    let world = batch(&[1, 2, 3, 4], &[2, 1, 0, 0, 1, 3]);
    let gear = [
        batch(&[5, 6, 7], &[2, 0, 1]),
        EquipmentBatch::default(),
        batch(&[8, 9, 10], &[0, 2, 1]),
    ];
    let mesh = Outline {
        vertices: &world.vertices,
        indices: &world.indices,
        equipment: &gear,
        insert_at: 3,
    };
    let (vertices, indices) = staged(&mesh, None);
    let ids: Vec<_> = vertices.iter().map(|v| v.material_id).collect();
    assert_eq!(ids, (1..=10).collect::<Vec<_>>());
    assert_eq!(indices, [2, 1, 0, 6, 4, 5, 7, 9, 8, 0, 1, 3]);
}

#[test]
fn threaded_upload_is_byte_identical_through_block_boundaries_and_tails() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(3)
        .build()
        .unwrap();
    let ids: Vec<_> = (0..(2 * BLOCK / size_of::<SceneVertex>() + 5) as u32).collect();
    let indices: Vec<_> = (0..(2 * BLOCK / 4 + 17) as u32)
        .map(|i| i % ids.len() as u32)
        .collect();
    let world = batch(&ids, &indices);
    let gear = [batch(&ids, &indices), batch(&ids[..3], &[0, 1, 2])];
    for insert_at in [0, 3, indices.len()] {
        let mesh = Outline {
            vertices: &world.vertices,
            indices: &world.indices,
            equipment: &gear,
            insert_at,
        };
        let (expected_v, expected_i) = staged(&mesh, None);
        let (actual_v, actual_i) = staged(&mesh, Some(&pool));
        assert_eq!(
            cast_slice::<_, u8>(&actual_v),
            cast_slice::<_, u8>(&expected_v)
        );
        assert_eq!(actual_i, expected_i);
    }
}
