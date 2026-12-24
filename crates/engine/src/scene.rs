use std::collections::HashMap;
use std::path::Path;

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Quat, Vec3};
use serde_json::Value;

use crate::EngineError;
use crate::combat::WeaponKind;
use crate::frame::{Faction, FrameModelKind};
use crate::frame_combat::FrameWeaponKind;
use serde::{Deserialize, Serialize};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct SceneVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
    pub outline_normal: [f32; 3],
    pub uv: [f32; 2],
    pub material_id: u32,
}

#[derive(Clone, Debug)]
pub struct SceneMesh {
    pub name: String,
    pub material_name: Option<String>,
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
    ConvexHull {
        vertices: Vec<Vec3>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrappleAnchorKind {
    Rooftop,
    Balcony,
    Chimney,
    TacticalFrameHatch,
    Ledge,
}

#[derive(Clone, Debug)]
pub struct GrappleAnchor {
    pub name: String,
    pub kind: GrappleAnchorKind,
    pub position: Vec3,
}

#[derive(Clone, Debug)]
pub struct TargetDummySpawn {
    pub name: String,
    pub position: Vec3,
    pub max_health: f32,
}

#[derive(Clone, Debug)]
pub struct WeaponPickupSpawn {
    pub name: String,
    pub kind: WeaponKind,
    pub position: Vec3,
}

#[derive(Clone, Debug)]
pub struct FrameSpawn {
    pub name: String,
    pub kind: FrameModelKind,
    pub position: Vec3,
    pub yaw: f32,
}

#[derive(Clone, Debug)]
pub struct FrameWeaponPickupSpawn {
    pub name: String,
    pub kind: FrameWeaponKind,
    pub position: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CapturePointId {
    A,
    B,
    C,
}

impl CapturePointId {
    pub const ALL: [Self; 3] = [Self::A, Self::B, Self::C];

    pub fn label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "A" | "a" => Some(Self::A),
            "B" | "b" => Some(Self::B),
            "C" | "c" => Some(Self::C),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CaptureZoneSpawn {
    pub id: CapturePointId,
    pub title: String,
    pub position: Vec3,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnerUnitKind {
    Infantry,
    Frame(FrameModelKind),
}

#[derive(Clone, Debug)]
pub struct UnitSpawner {
    pub name: String,
    pub faction: Faction,
    pub unit: SpawnerUnitKind,
    pub position: Vec3,
    pub yaw: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeKind {
    Pine,
    Maple,
}

#[derive(Clone, Copy, Debug)]
pub struct FoliageSpawn {
    pub kind: TreeKind,
    pub position: Vec3,
    pub yaw: f32,
    pub scale: f32,
}

#[derive(Clone, Debug)]
pub struct SectorScene {
    pub meshes: Vec<SceneMesh>,
    pub colliders: Vec<SceneCollider>,
    pub grapple_anchors: Vec<GrappleAnchor>,
    pub target_dummies: Vec<TargetDummySpawn>,
    pub weapon_pickups: Vec<WeaponPickupSpawn>,
    pub frame_weapon_pickups: Vec<FrameWeaponPickupSpawn>,
    pub frame_spawns: Vec<FrameSpawn>,
    pub capture_zones: Vec<CaptureZoneSpawn>,
    pub unit_spawners: Vec<UnitSpawner>,
    pub foliage_trees: Vec<FoliageSpawn>,
    pub pilot_spawn: Vec3,
    pub pilot_spawn_yaw: f32,
    pub has_pilot_spawn: bool,
}

impl SectorScene {
    pub fn load_glb(path: impl AsRef<Path>) -> Result<Self, EngineError> {
        let path = path.as_ref();
        let (document, buffers, _images) =
            gltf::import(path).map_err(|err| EngineError::Gltf(err.to_string()))?;

        let mut scene_out = Self {
            meshes: Vec::new(),
            colliders: Vec::new(),
            grapple_anchors: Vec::new(),
            target_dummies: Vec::new(),
            weapon_pickups: Vec::new(),
            frame_weapon_pickups: Vec::new(),
            frame_spawns: Vec::new(),
            capture_zones: Vec::new(),
            unit_spawners: Vec::new(),
            foliage_trees: Vec::new(),
            pilot_spawn: Vec3::new(0.0, 0.05, 12.0),
            pilot_spawn_yaw: 0.0,
            has_pilot_spawn: false,
        };

        for scene in document.scenes() {
            for node in scene.nodes() {
                visit_node(&node, Mat4::IDENTITY, &buffers, &mut scene_out)?;
            }
        }

        if scene_out.meshes.is_empty() {
            return Err(EngineError::Gltf(format!(
                "scene {} contained no mesh primitives",
                path.display()
            )));
        }

        // The hangar loadout replaces the first deployed Chassis. Keep the
        // dedicated Ironwall Sapper available regardless of glTF node order.
        if scene_out.frame_spawns.iter().any(|f| f.kind == FrameModelKind::Minuteman) {
            scene_out.frame_spawns.sort_by_key(|f| f.kind == FrameModelKind::IronwallSapper);
        }

        Ok(scene_out)
    }
}

fn parse_extras(node: &gltf::Node<'_>) -> Option<Value> {
    let raw = node.extras().as_ref()?;
    match serde_json::from_str::<Value>(raw.get()) {
        Ok(val) => Some(val),
        Err(err) => {
            eprintln!(
                "[scene] ignoring invalid extras JSON on node {:?}: {err}",
                node.name().unwrap_or("unnamed")
            );
            None
        }
    }
}

fn visit_node(
    node: &gltf::Node<'_>,
    parent_world: Mat4,
    buffers: &[gltf::buffer::Data],
    out: &mut SectorScene,
) -> Result<(), EngineError> {
    let local = Mat4::from_cols_array_2d(&node.transform().matrix());
    let world = parent_world * local;
    let node_name = node.name().unwrap_or("unnamed").to_string();
    let extras = parse_extras(node);

    if let Some(ref value) = extras
        && value.get("pilot_spawn").and_then(Value::as_bool) == Some(true)
    {
        let (_scale, rot, translation) = world.to_scale_rotation_translation();
        out.pilot_spawn = translation;
        // Pilot forward is (-sin(yaw), 0, -cos(yaw)), so yaw = atan2(-forward.x, -forward.z).
        let forward = rot * Vec3::NEG_Z;
        out.pilot_spawn_yaw = (-forward.x).atan2(-forward.z);
        out.has_pilot_spawn = true;
    }

    if let Some(anchor_tag) = extras
        .as_ref()
        .and_then(|v| v.get("grapple_anchor"))
        .and_then(Value::as_str)
    {
        let kind = match anchor_tag {
            "rooftop" => Some(GrappleAnchorKind::Rooftop),
            "balcony" => Some(GrappleAnchorKind::Balcony),
            "chimney" => Some(GrappleAnchorKind::Chimney),
            "frame_hatch" => Some(GrappleAnchorKind::TacticalFrameHatch),
            "ledge" => Some(GrappleAnchorKind::Ledge),
            other => {
                eprintln!("[scene] unknown grapple_anchor tag {other:?} on node {node_name:?}");
                None
            }
        };
        if let Some(kind) = kind {
            let (_scale, _rot, translation) = world.to_scale_rotation_translation();
            out.grapple_anchors.push(GrappleAnchor {
                name: node_name.clone(),
                kind,
                position: translation,
            });
        }
    }

    if let Some(dummy_tag) = extras
        .as_ref()
        .and_then(|v| v.get("target_dummy"))
        .and_then(Value::as_str)
    {
        if dummy_tag == "armored" {
            let max_health = extras
                .as_ref()
                .and_then(|v| v.get("max_health"))
                .and_then(Value::as_f64)
                .map(|h| h as f32)
                .unwrap_or(100.0)
                .max(1.0);
            let (_scale, _rot, translation) = world.to_scale_rotation_translation();
            out.target_dummies.push(TargetDummySpawn {
                name: node_name.clone(),
                position: translation,
                max_health,
            });
        } else {
            eprintln!("[scene] unknown target_dummy tag {dummy_tag:?} on node {node_name:?}");
        }
    }

    if let Some(pickup_tag) = extras
        .as_ref()
        .and_then(|v| v.get("weapon_pickup"))
        .and_then(Value::as_str)
    {
        let kind = match pickup_tag {
            "m76_minuteman_rifle" => Some(WeaponKind::M76MinutemanRifle),
            "crown_coil_carbine" => Some(WeaponKind::CrownCoilCarbine),
            "pilot_rail_musket" => Some(WeaponKind::PilotRailMusket),
            other => {
                eprintln!("[scene] unknown weapon_pickup tag {other:?} on node {node_name:?}");
                None
            }
        };
        if let Some(kind) = kind {
            let (_scale, _rot, translation) = world.to_scale_rotation_translation();
            out.weapon_pickups.push(WeaponPickupSpawn {
                name: node_name.clone(),
                kind,
                position: translation,
            });
        }
    }

    if let Some(frame_wpn_tag) = extras
        .as_ref()
        .and_then(|v| v.get("frame_weapon_pickup"))
        .and_then(Value::as_str)
    {
        if let Some(kind) = FrameWeaponKind::from_tag(frame_wpn_tag) {
            let (_scale, _rot, translation) = world.to_scale_rotation_translation();
            out.frame_weapon_pickups.push(FrameWeaponPickupSpawn {
                name: node_name.clone(),
                kind,
                position: translation,
            });
        } else {
            eprintln!(
                "[scene] unknown frame_weapon_pickup tag {frame_wpn_tag:?} on node {node_name:?}"
            );
        }
    }

    if let Some(frame_tag) = extras
        .as_ref()
        .and_then(|v| v.get("frame_spawn"))
        .and_then(Value::as_str)
    {
        if let Some(kind) = FrameModelKind::from_tag(frame_tag) {
            let (_scale, rot, translation) = world.to_scale_rotation_translation();
            let forward = rot * Vec3::NEG_Z;
            let yaw = (-forward.x).atan2(-forward.z);
            out.frame_spawns.push(FrameSpawn {
                name: node_name.clone(),
                kind,
                position: translation,
                yaw,
            });
        } else {
            eprintln!("[scene] unknown frame_spawn tag {frame_tag:?} on node {node_name:?}");
        }
    }

    if let Some(zone_tag) = extras
        .as_ref()
        .and_then(|v| v.get("capture_zone"))
        .and_then(Value::as_str)
    {
        if let Some(id) = CapturePointId::from_tag(zone_tag) {
            let (_scale, _rot, translation) = world.to_scale_rotation_translation();
            let title = extras
                .as_ref()
                .and_then(|v| v.get("title"))
                .and_then(Value::as_str)
                .unwrap_or(zone_tag)
                .to_string();
            let radius = extras
                .as_ref()
                .and_then(|v| v.get("radius"))
                .and_then(Value::as_f64)
                .map(|r| r as f32)
                .unwrap_or(18.0)
                .max(4.0);
            out.capture_zones.push(CaptureZoneSpawn {
                id,
                title,
                position: translation,
                radius,
            });
        } else {
            eprintln!("[scene] unknown capture_zone tag {zone_tag:?} on node {node_name:?}");
        }
    }

    if let Some(spawner_tag) = extras
        .as_ref()
        .and_then(|v| v.get("spawner"))
        .and_then(Value::as_str)
    {
        let team_tag = extras
            .as_ref()
            .and_then(|v| v.get("team"))
            .and_then(Value::as_str)
            .unwrap_or("crown");
        if let Some(faction) = Faction::from_tag(team_tag) {
            let unit = if spawner_tag == "infantry" {
                Some(SpawnerUnitKind::Infantry)
            } else {
                FrameModelKind::from_tag(spawner_tag).map(SpawnerUnitKind::Frame)
            };
            if let Some(unit) = unit {
                let (_scale, rot, translation) = world.to_scale_rotation_translation();
                let forward = rot * Vec3::NEG_Z;
                let yaw = (-forward.x).atan2(-forward.z);
                out.unit_spawners.push(UnitSpawner {
                    name: node_name.clone(),
                    faction,
                    unit,
                    position: translation,
                    yaw,
                });
            }
        } else {
            eprintln!("[scene] unknown team tag {team_tag:?} on node {node_name:?}");
        }
    }

    if let Some(tree_tag) = extras
        .as_ref()
        .and_then(|v| v.get("foliage_tree"))
        .and_then(Value::as_str)
    {
        let kind = match tree_tag {
            "pine" => Some(TreeKind::Pine),
            "maple" => Some(TreeKind::Maple),
            _ => None,
        };
        if let Some(kind) = kind {
            let (_scale, rot, translation) = world.to_scale_rotation_translation();
            let forward = rot * Vec3::NEG_Z;
            let yaw = (-forward.x).atan2(-forward.z);
            let scale = extras
                .as_ref()
                .and_then(|v| v.get("scale"))
                .and_then(Value::as_f64)
                .map(|s| s as f32)
                .unwrap_or(1.0)
                .clamp(0.4, 3.0);
            out.foliage_trees.push(FoliageSpawn {
                kind,
                position: translation,
                yaw,
                scale,
            });
        }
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
                    outline_normal: wn.to_array(),
                    uv: [0.0; 2],
                    material_id: 0,
                });
                tri_vertices.push(wp);
            }

            if raw_normals.is_none() {
                recompute_flat_normals(&mut vertices, &indices);
            }
            compute_smooth_outline_normals(&mut vertices);

            for tri in indices.as_chunks::<3>().0 {
                tri_indices.push([tri_base + tri[0], tri_base + tri[1], tri_base + tri[2]]);
            }

            out.meshes.push(SceneMesh {
                name: node_name.clone(),
                material_name: primitive.material().name().map(str::to_owned),
                vertices,
                indices,
            });
        }

        if let Some(tag) = collider_tag {
            match tag {
                "none" => {}
                "cuboid" if local_min.is_finite() && local_max.is_finite() => {
                    let local_center = (local_min + local_max) * 0.5;
                    let half_extents = ((local_max - local_min) * 0.5).max(Vec3::splat(0.01));
                    let center = translation + rotation * local_center;
                    out.colliders.push(SceneCollider {
                        name: node_name.clone(),
                        spec: ColliderSpec::Cuboid {
                            center,
                            rotation,
                            half_extents,
                        },
                    });
                }
                "convex" if !tri_vertices.is_empty() => {
                    out.colliders.push(SceneCollider {
                        name: node_name.clone(),
                        spec: ColliderSpec::ConvexHull {
                            vertices: tri_vertices,
                        },
                    });
                }
                "trimesh" if !tri_indices.is_empty() => {
                    out.colliders.push(SceneCollider {
                        name: node_name.clone(),
                        spec: ColliderSpec::Trimesh {
                            vertices: tri_vertices,
                            indices: tri_indices,
                        },
                    });
                }
                other => {
                    eprintln!("[scene] unknown collider tag {other:?} on node {node_name:?}");
                }
            }
        }
    }

    for child in node.children() {
        visit_node(&child, world, buffers, out)?;
    }

    Ok(())
}

fn recompute_flat_normals(vertices: &mut [SceneVertex], indices: &[u32]) {
    for tri in indices.as_chunks::<3>().0 {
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

/// Averages vertex normals across coincident positions so inverted-hull outlines stay watertight on hard-edged boxes.
pub(crate) fn compute_smooth_outline_normals(vertices: &mut [SceneVertex]) {
    let mut accum: HashMap<[i32; 3], Vec3> = HashMap::new();
    for v in vertices.iter() {
        let key = [
            (v.position[0] * 1000.0).round() as i32,
            (v.position[1] * 1000.0).round() as i32,
            (v.position[2] * 1000.0).round() as i32,
        ];
        *accum.entry(key).or_insert(Vec3::ZERO) += Vec3::from_array(v.normal);
    }
    for v in vertices.iter_mut() {
        let key = [
            (v.position[0] * 1000.0).round() as i32,
            (v.position[1] * 1000.0).round() as i32,
            (v.position[2] * 1000.0).round() as i32,
        ];
        let avg = accum
            .get(&key)
            .copied()
            .unwrap_or_else(|| Vec3::from_array(v.normal))
            .normalize_or(Vec3::from_array(v.normal));
        v.outline_normal = avg.to_array();
    }
}
