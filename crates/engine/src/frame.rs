use std::fs;
use std::path::Path;

use glam::{Mat3, Mat4, Vec3};
use serde::{Deserialize, Serialize};

use crate::EngineError;
use crate::scene::{SceneMesh, SceneVertex, compute_smooth_outline_normals};

/// Prototype model line for a seven-meter Tactical Frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FrameModelKind {
    Minuteman,
    RoyalDragoon,
}

impl FrameModelKind {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Minuteman => "MINUTEMAN MK.III",
            Self::RoyalDragoon => "ROYAL DRAGOON",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "minuteman" => Some(Self::Minuteman),
            "royal_dragoon" => Some(Self::RoyalDragoon),
            _ => None,
        }
    }

    pub fn default_glb_path(self) -> &'static str {
        match self {
            Self::Minuteman => "assets/models/minuteman_7m_rigged.glb",
            Self::RoyalDragoon => "assets/models/royal_dragoon_7m_rigged.glb",
        }
    }
}

/// Identifier for a portable Lantern Core that powers a Tactical Frame Chassis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LanternCoreId(pub u32);

/// Whether a Tactical Frame Chassis is dormant without a Core or powered with one docked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChassisPowerState {
    Inert,
    Powered { core: LanternCoreId },
}

/// Active camera view while piloting a powered Tactical Frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CameraMode {
    #[default]
    ThirdPersonChase,
    FirstPersonCockpit,
}

/// Tunable movement, collision, eject, and camera parameters for a 7m Tactical Frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameTuning {
    pub walk_speed: f32,
    pub dash_speed: f32,
    pub dash_duration: f32,
    pub dash_cooldown: f32,
    pub hop_velocity: f32,
    pub hop_cooldown: f32,
    pub gravity: f32,
    pub capsule_radius: f32,
    pub capsule_half_height: f32,
    pub max_hull: f32,
    pub critical_hull_ratio: f32,
    pub eject_up_velocity: f32,
    pub eject_back_velocity: f32,
    pub embark_range: f32,
    pub cockpit_eye_height: f32,
    pub chase_offset_right: f32,
    pub chase_offset_up: f32,
    pub chase_distance: f32,
}

impl FrameTuning {
    pub fn embedded_default() -> Self {
        Self::from_ron_str(include_str!("../../../assets/tuning/frame.ron"))
            .expect("embedded assets/tuning/frame.ron must be valid")
    }

    pub fn load_ron(path: impl AsRef<Path>) -> Result<Self, EngineError> {
        let path = path.as_ref();
        let text = fs::read_to_string(path).map_err(|source| EngineError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::from_ron_str(&text)
    }

    pub fn from_ron_str(text: &str) -> Result<Self, EngineError> {
        ron::from_str(text).map_err(|source| EngineError::Ron(source.to_string()))
    }
}

impl Default for FrameTuning {
    fn default() -> Self {
        Self::embedded_default()
    }
}

/// Loaded prototype mesh, skeleton joint names, and bounds for a 7m Tactical Frame `.glb`.
/// Vertices are oriented to face local `-Z` to match the simulation yaw convention (`yaw = 0 -> -Z`).
#[derive(Clone, Debug)]
pub struct FramePrototype {
    pub kind: FrameModelKind,
    pub mesh: SceneMesh,
    pub joint_names: Vec<String>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
}

impl FramePrototype {
    pub fn height(&self) -> f32 {
        self.bounds_max.y - self.bounds_min.y
    }

    pub fn load_glb(kind: FrameModelKind, path: impl AsRef<Path>) -> Result<Self, EngineError> {
        let path = path.as_ref();
        let (document, buffers, images) =
            gltf::import(path).map_err(|err| EngineError::Gltf(err.to_string()))?;

        let mut joint_names = Vec::new();
        if let Some(skin) = document.skins().next() {
            for joint in skin.joints() {
                joint_names.push(joint.name().unwrap_or("unnamed_joint").to_string());
            }
        }

        // Source prototype GLBs face +Z; rotate 180° around Y so local forward matches engine -Z.
        let forward_fix = Mat4::from_rotation_y(std::f32::consts::PI);

        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let mut bounds_min = Vec3::splat(f32::INFINITY);
        let mut bounds_max = Vec3::splat(f32::NEG_INFINITY);

        for scene in document.scenes() {
            for node in scene.nodes() {
                collect_frame_meshes(
                    &node,
                    forward_fix,
                    &buffers,
                    &images,
                    &mut vertices,
                    &mut indices,
                    &mut bounds_min,
                    &mut bounds_max,
                );
            }
        }

        if vertices.is_empty() || indices.is_empty() {
            return Err(EngineError::Gltf(format!(
                "frame prototype {} contained no triangle geometry",
                path.display()
            )));
        }

        compute_smooth_outline_normals(&mut vertices);

        Ok(Self {
            kind,
            mesh: SceneMesh {
                name: kind.display_name().to_string(),
                vertices,
                indices,
            },
            joint_names,
            bounds_min,
            bounds_max,
        })
    }
}

/// Read-only snapshot of a Tactical Frame in the Courtyard.
#[derive(Clone, Copy, Debug)]
pub struct FrameSnapshot {
    pub id: u32,
    pub kind: FrameModelKind,
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub grounded: bool,
    pub power: ChassisPowerState,
    pub hull: f32,
    pub max_hull: f32,
    pub hull_damage_ratio: f32,
    pub critical_eject_warning: bool,
    pub dash_cooldown: f32,
    pub dash_remaining: f32,
    pub hop_cooldown: f32,
    pub occupied_by_pilot: bool,
}

/// Computed camera pose and converged weapon aim line for a piloted Tactical Frame.
#[derive(Clone, Copy, Debug)]
pub struct FrameCameraSnapshot {
    pub mode: CameraMode,
    pub position: Vec3,
    pub look_dir: Vec3,
    pub aim_point: Vec3,
    pub weapon_muzzle: Vec3,
    pub weapon_aim_dir: Vec3,
    pub clamped: bool,
}

/// Discrete state transitions emitted by Tactical Frame interaction and locomotion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameEvent {
    CoreSlotted {
        frame_id: u32,
        core: LanternCoreId,
        kind: FrameModelKind,
    },
    CoreExtracted {
        frame_id: u32,
        core: LanternCoreId,
    },
    BootRefusedNoCore {
        frame_id: u32,
        kind: FrameModelKind,
    },
    PilotEmbarked {
        frame_id: u32,
        kind: FrameModelKind,
    },
    PilotEjected {
        frame_id: u32,
        launch_velocity: Vec3,
    },
    BoostDashed {
        frame_id: u32,
    },
    ThrusterHopped {
        frame_id: u32,
    },
    CameraToggled {
        mode: CameraMode,
    },
    HullDamaged {
        frame_id: u32,
        damage: f32,
        remaining_hull: f32,
        critical: bool,
    },
}

#[allow(clippy::too_many_arguments)]
fn collect_frame_meshes(
    node: &gltf::Node<'_>,
    parent_world: Mat4,
    buffers: &[gltf::buffer::Data],
    images: &[gltf::image::Data],
    out_vertices: &mut Vec<SceneVertex>,
    out_indices: &mut Vec<u32>,
    bounds_min: &mut Vec3,
    bounds_max: &mut Vec3,
) {
    let local = Mat4::from_cols_array_2d(&node.transform().matrix());
    let world = parent_world * local;
    let normal_mat = Mat3::from_mat4(world).inverse().transpose();

    if let Some(mesh) = node.mesh() {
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
            let raw_uvs: Option<Vec<[f32; 2]>> = reader
                .read_tex_coords(0)
                .map(|coords| coords.into_f32().collect());
            let prim_indices: Vec<u32> = match reader.read_indices() {
                Some(read_idx) => read_idx.into_u32().collect(),
                None => (0..local_positions.len() as u32).collect(),
            };

            let pbr = primitive.material().pbr_metallic_roughness();
            let factor = pbr.base_color_factor();
            let base_image = pbr
                .base_color_texture()
                .and_then(|info| images.get(info.texture().source().index()));

            let base_vertex = out_vertices.len() as u32;
            for (idx, &lp) in local_positions.iter().enumerate() {
                let wp = world.transform_point3(lp);
                *bounds_min = bounds_min.min(wp);
                *bounds_max = bounds_max.max(wp);
                let wn = raw_normals
                    .as_ref()
                    .and_then(|ns| ns.get(idx))
                    .map(|&n| (normal_mat * n).normalize_or(Vec3::Y))
                    .unwrap_or(Vec3::Y);
                let tex_color = match (base_image, raw_uvs.as_ref().and_then(|uvs| uvs.get(idx))) {
                    (Some(img), Some(&uv)) => sample_image_linear_rgba(img, uv),
                    _ => [1.0, 1.0, 1.0, 1.0],
                };
                let color = [
                    tex_color[0] * factor[0],
                    tex_color[1] * factor[1],
                    tex_color[2] * factor[2],
                    tex_color[3] * factor[3],
                ];
                out_vertices.push(SceneVertex {
                    position: wp.to_array(),
                    normal: wn.to_array(),
                    color,
                    outline_normal: wn.to_array(),
                });
            }
            for index in prim_indices {
                out_indices.push(base_vertex + index);
            }
        }
    }

    for child in node.children() {
        collect_frame_meshes(
            &child,
            world,
            buffers,
            images,
            out_vertices,
            out_indices,
            bounds_min,
            bounds_max,
        );
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn sample_image_linear_rgba(img: &gltf::image::Data, uv: [f32; 2]) -> [f32; 4] {
    if img.width == 0 || img.height == 0 {
        return [1.0, 1.0, 1.0, 1.0];
    }
    let u = uv[0].rem_euclid(1.0);
    let v = uv[1].rem_euclid(1.0);
    let x = ((u * (img.width - 1) as f32).round() as usize).min(img.width as usize - 1);
    let y = ((v * (img.height - 1) as f32).round() as usize).min(img.height as usize - 1);
    let px = y * img.width as usize + x;
    let p = &img.pixels;

    let [r, g, b, a] = match img.format {
        gltf::image::Format::R8G8B8A8 => {
            let i = px * 4;
            if i + 3 < p.len() {
                [
                    p[i] as f32 / 255.0,
                    p[i + 1] as f32 / 255.0,
                    p[i + 2] as f32 / 255.0,
                    p[i + 3] as f32 / 255.0,
                ]
            } else {
                [1.0, 1.0, 1.0, 1.0]
            }
        }
        gltf::image::Format::R8G8B8 => {
            let i = px * 3;
            if i + 2 < p.len() {
                [
                    p[i] as f32 / 255.0,
                    p[i + 1] as f32 / 255.0,
                    p[i + 2] as f32 / 255.0,
                    1.0,
                ]
            } else {
                [1.0, 1.0, 1.0, 1.0]
            }
        }
        gltf::image::Format::R8 => {
            let g = p.get(px).copied().unwrap_or(255) as f32 / 255.0;
            [g, g, g, 1.0]
        }
        _ => [0.7, 0.7, 0.7, 1.0],
    };

    [
        srgb_to_linear(r),
        srgb_to_linear(g),
        srgb_to_linear(b),
        a,
    ]
}
