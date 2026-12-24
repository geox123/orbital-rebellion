//! Replace the flat top of the water primitives with a continuous wave grid.
//! Only the renderer sees this geometry. The creek bed remains walkable terrain.
use glam::Vec3;
use orbital_rebellion_engine::{SceneMesh, SceneVertex, SectorScene};

pub(super) fn level(scene: &SectorScene) -> f32 {
    scene
        .meshes
        .iter()
        .find_map(|m| {
            if matches!(
                m.material_name.as_deref(),
                Some("water_creek" | "water_atlantic")
            ) {
                m.vertices.iter().map(|v| v.position[1]).reduce(f32::max)
            } else {
                None
            }
        })
        .unwrap_or(0.)
}

pub(super) fn append(
    mesh: &SceneMesh,
    vertices: &mut Vec<SceneVertex>,
    indices: &mut Vec<u32>,
) -> bool {
    let sea = match mesh.material_name.as_deref() {
        Some("water_creek") => false,
        Some("water_atlantic") => true,
        _ => return false,
    };
    let Some(&template) = mesh.vertices.first() else {
        return false;
    };
    let mut min = Vec3::from_array(template.position);
    let mut max = min;
    for vertex in &mesh.vertices {
        let p = Vec3::from_array(vertex.position);
        min = min.min(p);
        max = max.max(p);
    }
    // The authored flat box ends while the creek bed is still submerged.
    // Feather its outer edge into the terrain instead of exposing a vertical face.
    let (nx, nz) = if sea { (256u32, 256u32) } else { (64, 640) };
    let extent = (max - min) * 0.5;
    let center = min + extent;
    let first = vertices.len() as u32;
    for z in 0..=nz {
        let v = z as f32 * 2. / nz as f32 - 1.;
        for x in 0..=nx {
            let u = x as f32 * 2. / nx as f32 - 1.;
            // Concentrate ocean vertices at the ramparts, where spray and
            // silhouettes matter. Leave a low-density skirt out to the horizon.
            let ocean = |q: f32| q * (0.40 + 0.6 * q * q);
            let (dx, dz, y) = if sea {
                (ocean(u) * extent.x, ocean(v) * extent.z, max.y)
            } else {
                let edge = (u.abs() - 0.71).max(0.) / 0.29;
                let dz = v * extent.z;
                let bank = 1.30 + 0.025 * (dz * 1.27 + u).sin();
                (u * extent.x * bank, dz, max.y - 0.75 * edge.powi(2))
            };
            vertices.push(SceneVertex {
                position: [center.x + dx, y, center.z + dz],
                normal: Vec3::Y.to_array(),
                outline_normal: Vec3::Y.to_array(),
                uv: [dx, dz],
                material_id: 9,
                ..template
            });
            if x < nx && z < nz {
                let a = first + z * (nx + 1) + x;
                let b = a + nx + 1;
                indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
            }
        }
    }
    true
}

#[test]
fn water_surfaces_have_upward_faces_and_follow_the_real_sector_height() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenes");
    for (name, height) in [("concord_valley", -0.15), ("coastal_star_fort", -4.75)] {
        let scene = SectorScene::load_glb(root.join(format!("{name}.glb"))).unwrap();
        assert!((height - level(&scene)).abs() < 0.001);
        let mut v = vec![];
        let mut idx = vec![];
        assert!(scene.meshes.iter().any(|m| append(m, &mut v, &mut idx)));
        assert!(
            v.iter()
                .all(|p| p.position[1] <= height + 0.001 && p.material_id == 9)
        );
        for tri in idx.as_chunks::<3>().0 {
            let at = |i: usize| Vec3::from_array(v[tri[i] as usize].position);
            assert!((at(1) - at(0)).cross(at(2) - at(0)).y > 0.);
        }
    }
}
