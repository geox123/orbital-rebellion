use std::path::Path;

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Quat, Vec3};
use serde_json::Value;

use crate::EngineError;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct SceneVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct SceneMesh {
    pub name: String,
    pub vertices: Vec<SceneVertex>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Debug)]
pub enum ColliderSpec {
    Cuboid {
        center: Vec3,
        rotation: Quat,
        half_extents: Vec3,
    },
    Trimesh {
        vertices: Vec<Vec3>,
        indices: Vec<[u32; 3]>,
    },
}

#[derive(Clone, Debug)]
pub struct SceneCollider {
    pub name: String,
    pub spec: ColliderSpec,
}

#[derive(Clone, Debug)]
pub struct SectorScene {
    pub meshes: Vec<SceneMesh>,
    pub colliders: Vec<SceneCollider>,
    pub pilot_spawn: Vec3,
    pub pilot_spawn_yaw: f32,
}

impl SectorScene {
    pub fn load_glb(path: impl AsRef<Path>) -> Result<Self, EngineError> {
        let path = path.as_ref();
        let (document, buffers, _images) =
            gltf::import(path).map_err(|err| EngineError::Gltf(err.to_string()))?;

        let mut meshes = Vec::new();
        let mut colliders = Vec::new();
        let mut pilot_spawn = Vec3::new(0.0, 0.05, 12.0);
        let mut pilot_spawn_yaw = 0.0_f32;

        for scene in document.scenes() {
            for node in scene.nodes() {
                visit_node(
                    &node,
                    Mat4::IDENTITY,
                    &buffers,
                    &mut meshes,
                    &mut colliders,
                    &mut pilot_spawn,
                    &mut pilot_spawn_yaw,
                )?;
            }
        }

        if meshes.is_empty() {
            return Err(EngineError::Gltf(format!(
                "scene {} contained no mesh primitives",
                path.display()
            )));
        }

        Ok(Self {
            meshes,
            colliders,
            pilot_spawn,
            pilot_spawn_yaw,
        })
    }
}

fn parse_extras(node: &gltf::Node<'_>) -> Option<Value> {
    let raw = node.extras().as_ref()?;
    serde_json::from_str::<Value>(raw.get()).ok()
}

fn visit_node(
    node: &gltf::Node<'_>,
    parent_world: Mat4,
    buffers: &[gltf::buffer::Data],
    meshes: &mut Vec<SceneMesh>,
    colliders: &mut Vec<SceneCollider>,
    pilot_spawn: &mut Vec3,
    pilot_spawn_yaw: &mut f32,
) -> Result<(), EngineError> {
    let local = Mat4::from_cols_array_2d(&node.transform().matrix());
    let world = parent_world * local;
    let node_name = node.name().unwrap_or("unnamed").to_string();
    let extras = parse_extras(node);

    if let Some(ref value) = extras
        && value.get("pilot_spawn").and_then(Value::as_bool) == Some(true)
    {
        let (_scale, rot, translation) = world.to_scale_rotation_translation();
        *pilot_spawn = translation;
        let forward = rot * Vec3::NEG_Z;
        *pilot_spawn_yaw = forward.x.atan2(-forward.z);
    }

    let collider_tag = extras
        .as_ref()
        .and_then(|v| v.get("collider"))
        .and_then(Value::as_str);

    if let Some(mesh) = node.mesh() {
        let (scale, rotation, translation) = world.to_scale_rotation_translation();
        let normal_mat = Mat3::from_mat4(world).inverse().transpose();

        let mut local_min = Vec3::splat(f32::INFINITY);
        let mut local_max = Vec3::splat(f32::NEG_INFINITY);
        let mut tri_vertices = Vec::new();
        let mut tri_indices = Vec::new();

        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));
            let Some(positions_iter) = reader.read_positions() else {
                continue;
            };
            let local_positions: Vec<Vec3> = positions_iter.map(Vec3::from_array).collect();
            let raw_normals: Option<Vec<Vec3>> = reader
                .read_normals()
                .map(|iter| iter.map(Vec3::from_array).collect());
            let indices: Vec<u32> = match reader.read_indices() {
                Some(read_idx) => read_idx.into_u32().collect(),
                None => (0..local_positions.len() as u32).collect(),
            };

            let base_color = primitive
                .material()
                .pbr_metallic_roughness()
                .base_color_factor();

            let mut vertices = Vec::with_capacity(local_positions.len());
            let tri_base = tri_vertices.len() as u32;

            for (idx, &lp) in local_positions.iter().enumerate() {
                local_min = local_min.min(lp * scale);
                local_max = local_max.max(lp * scale);
                let wp = world.transform_point3(lp);
                let wn = raw_normals
                    .as_ref()
                    .and_then(|ns| ns.get(idx))
                    .map(|&n| (normal_mat * n).normalize_or(Vec3::Y))
                    .unwrap_or(Vec3::Y);
                vertices.push(SceneVertex {
                    position: wp.to_array(),
                    normal: wn.to_array(),
                    color: base_color,
                });
                tri_vertices.push(wp);
            }

            if raw_normals.is_none() {
                recompute_flat_normals(&mut vertices, &indices);
            }

            for tri in indices.chunks_exact(3) {
                tri_indices.push([tri_base + tri[0], tri_base + tri[1], tri_base + tri[2]]);
            }

            meshes.push(SceneMesh {
                name: node_name.clone(),
                vertices,
                indices,
            });
        }

        if let Some(tag) = collider_tag {
            match tag {
                "cuboid" if local_min.is_finite() && local_max.is_finite() => {
                    let local_center = (local_min + local_max) * 0.5;
                    let half_extents = ((local_max - local_min) * 0.5).max(Vec3::splat(0.01));
                    let center = translation + rotation * local_center;
                    colliders.push(SceneCollider {
                        name: node_name.clone(),
                        spec: ColliderSpec::Cuboid {
                            center,
                            rotation,
                            half_extents,
                        },
                    });
                }
                "trimesh" if !tri_indices.is_empty() => {
                    colliders.push(SceneCollider {
                        name: node_name.clone(),
                        spec: ColliderSpec::Trimesh {
                            vertices: tri_vertices,
                            indices: tri_indices,
                        },
                    });
                }
                _ => {}
            }
        }
    }

    for child in node.children() {
        visit_node(
            &child,
            world,
            buffers,
            meshes,
            colliders,
            pilot_spawn,
            pilot_spawn_yaw,
        )?;
    }

    Ok(())
}

fn recompute_flat_normals(vertices: &mut [SceneVertex], indices: &[u32]) {
    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i2 >= vertices.len() {
            continue;
        }
        let p0 = Vec3::from_array(vertices[i0].position);
        let p1 = Vec3::from_array(vertices[i1].position);
        let p2 = Vec3::from_array(vertices[i2].position);
        let n = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Y).to_array();
        vertices[i0].normal = n;
        vertices[i1].normal = n;
        vertices[i2].normal = n;
    }
}
