//! Shared meshes for articulated Infantry and Frame equipment. Upload the reusable pieces once per model and
//! send the current joint palette once per pose for all views.
use super::{FrameGpuMesh, Mat4, ObjectUniforms, SceneVertex, create_object_uniform};
use crate::combat_visuals::viewmodel::Part;
use crate::rig::Skin;
use glam::{Affine3A, Quat, Vec3};

// A segmented Militia uniform has 15 rigid pieces. Field uniforms
// have 28 joints with separate position and normal transforms.
const PIECES: usize = 15;
const BONES: usize = 28;
pub(super) const JOINTS: usize = 2 * BONES;

#[derive(Clone, Copy)]
struct Model {
    parts: [Option<&'static Part>; PIECES],
    field: Option<(&'static Skin, bool)>,
    scale: f32,
}

pub(crate) struct Pose {
    model: Model,
    joints: [[[f32; 4]; 4]; JOINTS],
    next: usize,
}

impl Pose {
    pub(crate) fn new(scale: f32) -> Self {
        Self {
            model: Model {
                parts: [None; PIECES],
                field: None,
                scale,
            },
            joints: [[[0.; 4]; 4]; JOINTS],
            next: 0,
        }
    }

    pub(crate) fn field(skin: &'static Skin, crown: bool, palette: &[Affine3A; BONES]) -> Self {
        let mut pose = Self::new(1.);
        pose.model.field = Some((skin, crown));
        pose.next = JOINTS;
        for (i, &joint) in palette.iter().enumerate() {
            pose.joints[i] = Mat4::from(joint).to_cols_array_2d();
            // Segment stretch is nonuniform. Blend normal vectors only
            // after transforming them with the inverse transpose.
            let normal = joint.matrix3.inverse().transpose();
            pose.joints[BONES + i] = Mat4::from_mat3a(normal).to_cols_array_2d();
        }
        pose
    }

    pub(crate) fn place(&mut self, part: &'static Part, origin: Vec3, rotation: Quat) {
        self.model.parts[self.next] = Some(part);
        self.joints[self.next] =
            Mat4::from_rotation_translation(rotation, origin).to_cols_array_2d();
        self.next += 1;
    }

    #[cfg(test)]
    pub(crate) fn posed_mesh(&self) -> (Vec<SceneVertex>, Vec<u32>) {
        let (mut vertices, indices) = assemble(&self.model);
        for v in &mut vertices {
            if self.model.field.is_some() {
                let mut p = Vec3::ZERO;
                let mut n = Vec3::ZERO;
                let ids = v.outline_normal[0] as u32;
                for (i, w) in v.color.into_iter().enumerate() {
                    let joint = ((ids >> (i * 5)) & 31) as usize;
                    let point = Mat4::from_cols_array_2d(&self.joints[joint]);
                    let normal = Mat4::from_cols_array_2d(&self.joints[joint + BONES]);
                    p += point.transform_point3(v.position.into()) * w;
                    n += normal.transform_vector3(v.normal.into()) * w;
                }
                v.position = p.to_array();
                v.color = [1.; 4];
                v.normal = n.normalize_or(Vec3::Y).to_array();
                continue;
            }
            let bone = v.outline_normal[0] as usize;
            let matrix = Mat4::from_cols_array_2d(&self.joints[bone]);
            v.position = matrix.transform_point3(v.position.into()).to_array();
            v.normal = matrix.transform_vector3(v.normal.into()).to_array();
        }
        (vertices, indices)
    }
}

#[derive(Default)]
pub(super) struct Batch {
    models: Vec<(Model, FrameGpuMesh)>,
    slots: Vec<Slot>,
    active: usize,
}

struct Slot {
    model: usize,
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

// Each part is a permanent entry in the uniform library. Two poses can
// share a mesh only if their full ordered set of pieces is identical.
fn same_model(a: &Model, b: &Model) -> bool {
    match (a.field, b.field) {
        (Some((a, x)), Some((b, y))) => return x == y && std::ptr::eq(a, b),
        (None, None) => {}
        _ => return false,
    }
    a.scale == b.scale
        && a.parts.iter().zip(&b.parts).all(|(a, b)| match (a, b) {
            (Some(a), Some(b)) => std::ptr::eq(*a, *b),
            (None, None) => true,
            _ => false,
        })
}

fn assemble(model: &Model) -> (Vec<SceneVertex>, Vec<u32>) {
    if let Some((skin, crown)) = model.field {
        // Four validated 5-bit joint IDs fit exactly in one f32. The
        // textured uniform has a white tint, leaving color for weights.
        let vertices = skin
            .vertices
            .iter()
            .map(|v| {
                let [a, b, c, d] = v.joints.map(u32::from);
                let ids = a | (b << 5) | (c << 10) | (d << 15);
                SceneVertex {
                    position: v.position.to_array(),
                    normal: v.normal.to_array(),
                    outline_normal: [ids as f32, 0., 0.],
                    color: v.weights,
                    uv: v.uv,
                    material_id: 26 + u32::from(crown),
                }
            })
            .collect();
        return (vertices, skin.indices.clone());
    }
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (joint, part) in model.parts.iter().enumerate() {
        let Some(part) = part else { continue };
        let base = vertices.len() as u32;
        vertices.extend(part.vertices.iter().map(|v| SceneVertex {
            position: v.position.map(|p| p * model.scale),
            // Frame meshes use this channel for leg weights. Rigid
            // uniforms use exactly one joint per vertex.
            outline_normal: [joint as f32, 0., 0.],
            ..*v
        }));
        indices.extend(part.indices.iter().map(|i| base + i));
    }
    (vertices, indices)
}

fn upload(device: &wgpu::Device, parts: &Model) -> FrameGpuMesh {
    let (vertices, indices) = assemble(parts);
    FrameGpuMesh::upload(device, &vertices, &indices)
}

impl Batch {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let mut batch = Self::default();
        for (skin, crown) in crate::combat_visuals::infantry::field::loaded() {
            let model = Model {
                field: Some((skin, crown)),
                parts: [None; PIECES],
                scale: 1.,
            };
            batch.models.push((model, upload(device, &model)));
        }
        batch
    }

    pub(super) fn update<'a>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        poses: impl Iterator<Item = &'a Pose>,
    ) {
        self.active = 0;
        for (i, pose) in poses.enumerate() {
            self.active += 1;
            let model = self
                .models
                .iter()
                .position(|(parts, _)| same_model(parts, &pose.model))
                .unwrap_or_else(|| {
                    self.models.push((pose.model, upload(device, &pose.model)));
                    self.models.len() - 1
                });
            if i == self.slots.len() {
                let (buffer, group) =
                    create_object_uniform(device, layout, "rigid_pose", Mat4::IDENTITY, [1.; 4]);
                self.slots.push(Slot {
                    model,
                    buffer,
                    group,
                });
            }
            let slot = &mut self.slots[i];
            slot.model = model;
            let data = ObjectUniforms {
                model: Mat4::IDENTITY.to_cols_array_2d(),
                tint: [1.; 4],
                joints: pose.joints,
                gait: [if pose.model.field.is_some() { 3. } else { 2. }, 0., 0., 0.],
            };
            queue.write_buffer(&slot.buffer, 0, data.active_bytes(pose.next));
        }
    }

    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, views: u32) {
        for slot in &self.slots[..self.active] {
            let mesh = &self.models[slot.model].1;
            pass.set_bind_group(1, &slot.group, &[]);
            pass.set_vertex_buffer(0, mesh.vb.slice(..));
            pass.set_index_buffer(mesh.ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.index_count, 0, 0..views);
        }
    }
}

#[test]
fn model_key_preserves_part_order_and_units_but_ignores_pose() {
    static ARM: Part = Part {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    static RIFLE: Part = Part {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    let mut rest = Pose::new(0.01);
    rest.place(&ARM, Vec3::ZERO, Quat::IDENTITY);
    rest.place(&RIFLE, Vec3::ZERO, Quat::IDENTITY);
    let mut moving = Pose::new(0.01);
    moving.place(&ARM, Vec3::X, Quat::from_rotation_z(0.3));
    assert!(!same_model(&rest.model, &moving.model));
    moving.place(&RIFLE, Vec3::Y, Quat::from_rotation_y(0.7));
    assert!(same_model(&rest.model, &moving.model));
    moving.model.parts.swap(0, 1);
    assert!(!same_model(&rest.model, &moving.model));
    moving.model.parts.swap(0, 1);
    moving.model.scale = 0.001;
    assert!(!same_model(&rest.model, &moving.model));
}

#[test]
fn object_palette_matches_the_shader_layouts() {
    assert_eq!(std::mem::offset_of!(ObjectUniforms, joints), 96);
    assert_eq!(std::mem::offset_of!(ObjectUniforms, gait), 80);
    assert_eq!(size_of::<ObjectUniforms>(), 96 + JOINTS * 64);
    for source in [
        include_str!("../../../../assets/shaders/surface.wgsl"),
        include_str!("../../../../assets/shaders/reflection.wgsl"),
    ] {
        let object = source
            .split_once("struct ObjectUniforms {")
            .unwrap()
            .1
            .split_once('}')
            .unwrap()
            .0;
        let layout = object.split_whitespace().collect::<String>();
        assert!(layout.ends_with(&format!("gait:vec4f,joints:array<mat4x4f,{JOINTS}>,")));
    }
}
