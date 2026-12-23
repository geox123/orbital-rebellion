use std::fs;
use std::path::Path;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use orbital_rebellion_engine::{
    BaseRigLineage, FrameModelKind, FramePartKind, FramePrototype, SceneVertex, SectorScene,
    TreeKind,
};
use wgpu::util::DeviceExt;
use winit::window::Window;

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SUN_DIR: [f32; 3] = [-0.42, 0.58, -0.70];
const FOG_COLOR: [f32; 3] = [0.76, 0.64, 0.50];
const OUTLINE_WIDTH: f32 = 0.022;

#[derive(Clone, Copy)]
pub struct CameraView {
    pub eye: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

#[derive(Clone, Copy)]
pub struct FrameDrawCall {
    pub origin_kind: FrameModelKind,
    pub part: FramePartKind,
    pub model: Mat4,
    pub tint: [f32; 4],
}

#[derive(Clone, Copy)]
pub struct CockpitOverlayState {
    pub hull_damage_ratio: f32,
    pub critical_eject_warning: bool,
    pub optics_comms_degraded: bool,
    pub shield_raised: bool,
    pub graft_progress: f32,
}

pub struct RenderFrameParams<'a> {
    pub camera: CameraView,
    pub time_sec: f32,
    pub frame_draws: &'a [FrameDrawCall],
    pub cockpit_overlay: Option<CockpitOverlayState>,
    pub storm_flagship_factor: f32,
    pub egui_output: egui::FullOutput,
    pub egui_ctx: &'a egui::Context,
    pub pixels_per_point: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    camera_pos_time: [f32; 4],
    sun_dir_outline: [f32; 4],
    fog_color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ObjectUniforms {
    model: [[f32; 4]; 4],
    tint: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CockpitUniforms {
    params: [f32; 4],
    status_flags: [f32; 4],
}

struct FrameGpuMesh {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    index_count: u32,
}

struct FramePrototypeGpuMeshes {
    parts: [FrameGpuMesh; 8],
}

fn pack_uniforms(view_proj: Mat4, eye: Vec3, time_sec: f32, storm_flagship_factor: f32) -> FrameUniforms {
    let t = storm_flagship_factor.clamp(0.0, 1.0);
    let fog = [
        FOG_COLOR[0] * (1.0 - t) + 0.14 * t,
        FOG_COLOR[1] * (1.0 - t) + 0.16 * t,
        FOG_COLOR[2] * (1.0 - t) + 0.22 * t,
        storm_flagship_factor,
    ];
    FrameUniforms {
        view_proj: view_proj.to_cols_array_2d(),
        inv_view_proj: view_proj.inverse().to_cols_array_2d(),
        camera_pos_time: [eye.x, eye.y, eye.z, time_sec],
        sun_dir_outline: [SUN_DIR[0], SUN_DIR[1], SUN_DIR[2], OUTLINE_WIDTH],
        fog_color: fog,
    }
}

struct DynamicMeshBuffer {
    label: &'static str,
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    index_count: u32,
    vert_cap: usize,
    idx_cap: usize,
}

impl DynamicMeshBuffer {
    fn new(device: &wgpu::Device, label: &'static str, vert_cap: usize, idx_cap: usize) -> Self {
        let (vb, ib) = create_dynamic_buffers(device, label, vert_cap, idx_cap);
        Self {
            label,
            vb,
            ib,
            index_count: 0,
            vert_cap,
            idx_cap,
        }
    }

    fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        verts: &[SceneVertex],
        indices: &[u32],
    ) {
        if indices.is_empty() || verts.is_empty() {
            self.index_count = 0;
            return;
        }
        if verts.len() > self.vert_cap || indices.len() > self.idx_cap {
            self.vert_cap = verts.len().next_power_of_two().max(self.vert_cap * 2);
            self.idx_cap = indices.len().next_power_of_two().max(self.idx_cap * 2);
            let (vb, ib) = create_dynamic_buffers(device, self.label, self.vert_cap, self.idx_cap);
            self.vb = vb;
            self.ib = ib;
        }
        queue.write_buffer(&self.vb, 0, bytemuck::cast_slice(verts));
        queue.write_buffer(&self.ib, 0, bytemuck::cast_slice(indices));
        self.index_count = indices.len() as u32;
    }
}

pub struct GpuRenderer {
    surface: wgpu::Surface<'static>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth_view: wgpu::TextureView,
    adapter_label: String,

    uniform_buffer: wgpu::Buffer,
    uniform_bind_group_layout: wgpu::BindGroupLayout,
    uniform_bind_group: wgpu::BindGroup,

    object_bgl: wgpu::BindGroupLayout,
    identity_object_bg: wgpu::BindGroup,
    frame_object_bgs: Vec<(wgpu::Buffer, wgpu::BindGroup)>,

    cockpit_uniform_buffer: wgpu::Buffer,
    cockpit_bgl: wgpu::BindGroupLayout,
    cockpit_bg: wgpu::BindGroup,

    sky_pipeline: wgpu::RenderPipeline,
    toon_pipeline: wgpu::RenderPipeline,
    outline_pipeline: wgpu::RenderPipeline,
    cockpit_pipeline: wgpu::RenderPipeline,

    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,

    minuteman_mesh: FramePrototypeGpuMeshes,
    dragoon_mesh: FramePrototypeGpuMeshes,

    dynamic_outlined: DynamicMeshBuffer,
    tracers: DynamicMeshBuffer,

    pip_uniform_buffer: wgpu::Buffer,
    pip_uniform_bg: wgpu::BindGroup,
    pip_view: wgpu::TextureView,
    pip_depth_view: wgpu::TextureView,
    pip_texture_id: egui::TextureId,

    pub egui_renderer: egui_wgpu::Renderer,
}

impl GpuRenderer {
    pub fn new(
        window: Arc<Window>,
        scene: &SectorScene,
        minuteman: &FramePrototype,
        dragoon: &FramePrototype,
        sky_shader_path: &Path,
        toon_shader_path: &Path,
        cockpit_shader_path: &Path,
    ) -> Result<Self, String> {
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);

        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("create_surface failed: {e}"))?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::None,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("no compatible GPU adapter found: {e}"))?;

        let info = adapter.get_info();
        let adapter_label = format!("{} ({:?})", info.name, info.backend);

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("orbital_rebellion_device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
        }))
        .map_err(|e| format!("request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .unwrap_or(caps.formats[0]);
        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
            wgpu::PresentMode::Fifo
        } else {
            caps.present_modes[0]
        };

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width,
            height,
            present_mode,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let depth_view = create_depth_view(&device, width, height);

        let initial_uniforms = pack_uniforms(Mat4::IDENTITY, Vec3::ZERO, 0.0, 0.0);
        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("frame_uniforms"),
            contents: bytemuck::bytes_of(&initial_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let uniform_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("frame_uniform_bgl"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame_uniform_bg"),
            layout: &uniform_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let object_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("object_uniform_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let (_, identity_object_bg) =
            create_object_uniform(&device, &object_bgl, "identity_object", Mat4::IDENTITY, [1.0; 4]);
        let frame_object_bgs = (0..2)
            .map(|i| {
                create_object_uniform(
                    &device,
                    &object_bgl,
                    &format!("frame_object_{i}"),
                    Mat4::IDENTITY,
                    [1.0; 4],
                )
            })
            .collect();

        let cockpit_uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cockpit_uniforms"),
            contents: bytemuck::bytes_of(&CockpitUniforms {
                params: [0.0, 0.0, 0.0, 16.0 / 9.0],
                status_flags: [0.0, 0.0, 0.0, 0.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let cockpit_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cockpit_uniform_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let cockpit_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cockpit_uniform_bg"),
            layout: &cockpit_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: cockpit_uniform_buffer.as_entire_binding(),
            }],
        });

        let sky_wgsl = fs::read_to_string(sky_shader_path)
            .map_err(|e| format!("failed to read {}: {e}", sky_shader_path.display()))?;
        let toon_wgsl = fs::read_to_string(toon_shader_path)
            .map_err(|e| format!("failed to read {}: {e}", toon_shader_path.display()))?;
        let cockpit_wgsl = fs::read_to_string(cockpit_shader_path)
            .map_err(|e| format!("failed to read {}: {e}", cockpit_shader_path.display()))?;

        let sky_pipeline =
            build_sky_pipeline(&device, &uniform_bind_group_layout, format, &sky_wgsl)?;
        let (toon_pipeline, outline_pipeline) = build_toon_pipelines(
            &device,
            &uniform_bind_group_layout,
            &object_bgl,
            format,
            &toon_wgsl,
        )?;
        let cockpit_pipeline =
            build_cockpit_pipeline(&device, &cockpit_bgl, format, &cockpit_wgsl)?;

        let (vertex_buffer, index_buffer, index_count) = create_scene_buffers(&device, scene);
        let minuteman_mesh = create_frame_gpu_mesh(&device, "minuteman_7m", minuteman);
        let dragoon_mesh = create_frame_gpu_mesh(&device, "royal_dragoon_7m", dragoon);
        let dynamic_outlined = DynamicMeshBuffer::new(&device, "dynamic_outlined", 2048, 3072);
        let tracers = DynamicMeshBuffer::new(&device, "tracers", 256, 384);

        let mut egui_renderer = egui_wgpu::Renderer::new(
            &device,
            format,
            egui_wgpu::RendererOptions {
                msaa_samples: 1,
                depth_stencil_format: None,
                dithering: true,
                predictable_texture_filtering: false,
            },
        );
        let pip_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tactical_pip_color"),
            size: wgpu::Extent3d {
                width: 480,
                height: 270,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let pip_uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("pip_frame_uniforms"),
            contents: bytemuck::bytes_of(&initial_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let pip_uniform_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pip_frame_uniform_bg"),
            layout: &uniform_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: pip_uniform_buffer.as_entire_binding(),
            }],
        });
        let pip_view = pip_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let pip_depth_view = create_depth_view(&device, 480, 270);
        let pip_texture_id =
            egui_renderer.register_native_texture(&device, &pip_view, wgpu::FilterMode::Linear);

        Ok(Self {
            surface,
            device,
            queue,
            config,
            depth_view,
            adapter_label,
            uniform_buffer,
            uniform_bind_group_layout,
            uniform_bind_group,
            object_bgl,
            identity_object_bg,
            frame_object_bgs,
            cockpit_uniform_buffer,
            cockpit_bgl,
            cockpit_bg,
            sky_pipeline,
            toon_pipeline,
            outline_pipeline,
            cockpit_pipeline,
            vertex_buffer,
            index_buffer,
            index_count,
            minuteman_mesh,
            dragoon_mesh,
            dynamic_outlined,
            tracers,
            pip_uniform_buffer,
            pip_uniform_bg,
            pip_view,
            pip_depth_view,
            pip_texture_id,
            egui_renderer,
        })
    }

    pub fn adapter_label(&self) -> &str {
        &self.adapter_label
    }

    pub fn pip_texture_id(&self) -> egui::TextureId {
        self.pip_texture_id
    }

    /// Renders the throttled `480×270` offscreen recon preview used inside the overhead tactical map.
    pub fn render_pip_preview(
        &mut self,
        camera: CameraView,
        time_sec: f32,
        frame_draws: &[FrameDrawCall],
    ) {
        let proj = glam::camera::rh::proj::directx::perspective(
            62.0_f32.to_radians(),
            480.0 / 270.0,
            0.5,
            450.0,
        );
        let (sin_y, cos_y) = camera.yaw.sin_cos();
        let (sin_p, cos_p) = camera.pitch.sin_cos();
        let forward = Vec3::new(-sin_y * cos_p, sin_p, -cos_y * cos_p).normalize_or(Vec3::NEG_Z);
        let view = glam::camera::rh::view::look_to_mat4(camera.eye, forward, Vec3::Y);
        let uniforms = pack_uniforms(proj * view, camera.eye, time_sec, 0.0);
        self.queue
            .write_buffer(&self.pip_uniform_buffer, 0, bytemuck::bytes_of(&uniforms));

        self.upload_frame_draw_uniforms(frame_draws);

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pip_encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pip_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.pip_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.22,
                            g: 0.30,
                            b: 0.42,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.pip_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.sky_pipeline);
            pass.set_bind_group(0, &self.pip_uniform_bg, &[]);
            pass.draw(0..3, 0..1);
            if self.index_count > 0 {
                pass.set_bind_group(1, &self.identity_object_bg, &[]);
                pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
                pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.toon_pipeline);
                pass.draw_indexed(0..self.index_count, 0, 0..1);
            }
            for (i, draw) in frame_draws.iter().enumerate() {
                let rig = match draw.origin_kind.base_rig() {
                    BaseRigLineage::MilitiaGen2 => &self.minuteman_mesh,
                    BaseRigLineage::CrownGen4 => &self.dragoon_mesh,
                };
                let mesh = &rig.parts[draw.part as usize];
                if mesh.index_count == 0 {
                    continue;
                }
                pass.set_bind_group(1, &self.frame_object_bgs[i].1, &[]);
                pass.set_vertex_buffer(0, mesh.vb.slice(..));
                pass.set_index_buffer(mesh.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.toon_pipeline);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
            }
            if self.dynamic_outlined.index_count > 0 {
                pass.set_bind_group(1, &self.identity_object_bg, &[]);
                pass.set_vertex_buffer(0, self.dynamic_outlined.vb.slice(..));
                pass.set_index_buffer(
                    self.dynamic_outlined.ib.slice(..),
                    wgpu::IndexFormat::Uint32,
                );
                pass.set_pipeline(&self.toon_pipeline);
                pass.draw_indexed(0..self.dynamic_outlined.index_count, 0, 0..1);
            }
            if self.tracers.index_count > 0 {
                pass.set_bind_group(1, &self.identity_object_bg, &[]);
                pass.set_vertex_buffer(0, self.tracers.vb.slice(..));
                pass.set_index_buffer(self.tracers.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.toon_pipeline);
                pass.draw_indexed(0..self.tracers.index_count, 0, 0..1);
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
    }

    fn upload_frame_draw_uniforms(&mut self, frame_draws: &[FrameDrawCall]) {
        while self.frame_object_bgs.len() < frame_draws.len() {
            let idx = self.frame_object_bgs.len();
            self.frame_object_bgs.push(create_object_uniform(
                &self.device,
                &self.object_bgl,
                &format!("frame_object_{idx}"),
                Mat4::IDENTITY,
                [1.0; 4],
            ));
        }
        for (i, draw) in frame_draws.iter().enumerate() {
            let obj = ObjectUniforms {
                model: draw.model.to_cols_array_2d(),
                tint: draw.tint,
            };
            self.queue
                .write_buffer(&self.frame_object_bgs[i].0, 0, bytemuck::bytes_of(&obj));
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.depth_view = create_depth_view(&self.device, width, height);
    }

    pub fn upload_scene(&mut self, scene: &SectorScene) {
        let (vb, ib, count) = create_scene_buffers(&self.device, scene);
        self.vertex_buffer = vb;
        self.index_buffer = ib;
        self.index_count = count;
    }

    pub fn upload_dynamic_meshes(
        &mut self,
        outlined_verts: &[SceneVertex],
        outlined_indices: &[u32],
        tracer_verts: &[SceneVertex],
        tracer_indices: &[u32],
    ) {
        self.dynamic_outlined
            .upload(&self.device, &self.queue, outlined_verts, outlined_indices);
        self.tracers
            .upload(&self.device, &self.queue, tracer_verts, tracer_indices);
    }

    pub fn reload_sky_shader(&mut self, path: &Path) -> Result<(), String> {
        let src = fs::read_to_string(path).map_err(|e| format!("read sky shader: {e}"))?;
        let pipeline = build_sky_pipeline(
            &self.device,
            &self.uniform_bind_group_layout,
            self.config.format,
            &src,
        )?;
        self.sky_pipeline = pipeline;
        Ok(())
    }

    pub fn reload_toon_shader(&mut self, path: &Path) -> Result<(), String> {
        let src = fs::read_to_string(path).map_err(|e| format!("read toon shader: {e}"))?;
        let (toon, outline) = build_toon_pipelines(
            &self.device,
            &self.uniform_bind_group_layout,
            &self.object_bgl,
            self.config.format,
            &src,
        )?;
        self.toon_pipeline = toon;
        self.outline_pipeline = outline;
        Ok(())
    }

    pub fn reload_cockpit_shader(&mut self, path: &Path) -> Result<(), String> {
        let src = fs::read_to_string(path).map_err(|e| format!("read cockpit shader: {e}"))?;
        let pipeline =
            build_cockpit_pipeline(&self.device, &self.cockpit_bgl, self.config.format, &src)?;
        self.cockpit_pipeline = pipeline;
        Ok(())
    }

    pub fn view_proj_matrix(&self, camera: CameraView) -> Mat4 {
        let aspect = (self.config.width as f32 / self.config.height.max(1) as f32).max(0.1);
        let proj = glam::camera::rh::proj::directx::perspective(
            72.0_f32.to_radians(),
            aspect,
            0.1,
            400.0,
        );
        let (sin_y, cos_y) = camera.yaw.sin_cos();
        let (sin_p, cos_p) = camera.pitch.sin_cos();
        let forward = Vec3::new(-sin_y * cos_p, sin_p, -cos_y * cos_p).normalize_or(Vec3::NEG_Z);
        let up = glam::Quat::from_axis_angle(forward, camera.roll) * Vec3::Y;
        let view = glam::camera::rh::view::look_to_mat4(camera.eye, forward, up);
        proj * view
    }

    pub fn render_frame(&mut self, params: RenderFrameParams<'_>) -> FrameStatus {
        let RenderFrameParams {
            camera,
            time_sec,
            frame_draws,
            cockpit_overlay,
            egui_output,
            egui_ctx,
            pixels_per_point,
            storm_flagship_factor,
        } = params;
        let view_proj = self.view_proj_matrix(camera);
        let uniforms = pack_uniforms(view_proj, camera.eye, time_sec, storm_flagship_factor);
        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));

        self.upload_frame_draw_uniforms(frame_draws);

        if let Some(overlay) = cockpit_overlay {
            let aspect = (self.config.width as f32 / self.config.height.max(1) as f32).max(0.5);
            let cu = CockpitUniforms {
                params: [
                    overlay.hull_damage_ratio,
                    time_sec,
                    if overlay.critical_eject_warning {
                        1.0
                    } else {
                        0.0
                    },
                    aspect,
                ],
                status_flags: [
                    if overlay.optics_comms_degraded {
                        1.0
                    } else {
                        0.0
                    },
                    if overlay.shield_raised { 1.0 } else { 0.0 },
                    overlay.graft_progress.clamp(0.0, 1.0),
                    0.0,
                ],
            };
            self.queue
                .write_buffer(&self.cockpit_uniform_buffer, 0, bytemuck::bytes_of(&cu));
        }

        let mut egui_output = egui_output;
        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.config.width, self.config.height],
            pixels_per_point,
        };
        let paint_jobs = egui_ctx.tessellate(egui_output.shapes, egui_output.pixels_per_point);
        let textures_set = std::mem::take(&mut egui_output.textures_delta.set);
        let free_textures = std::mem::take(&mut egui_output.textures_delta.free);
        for (id, deltas) in &textures_set {
            for delta in deltas {
                self.egui_renderer
                    .update_texture(&self.device, &self.queue, *id, delta);
            }
        }

        let (frame, suboptimal) = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex) => (tex, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(tex) => (tex, true),
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                self.free_egui_textures(&free_textures);
                return FrameStatus::Reconfigure;
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                self.free_egui_textures(&free_textures);
                return FrameStatus::Skipped;
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                eprintln!("[wgpu] surface validation error acquiring frame");
                self.free_egui_textures(&free_textures);
                return FrameStatus::Skipped;
            }
        };
        let color_view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame_encoder"),
            });

        self.egui_renderer.update_buffers(
            &self.device,
            &self.queue,
            &mut encoder,
            &paint_jobs,
            &screen_descriptor,
        );

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.25,
                            g: 0.35,
                            b: 0.48,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            // 1. Procedural Crown Ring sky dome.
            pass.set_pipeline(&self.sky_pipeline);
            pass.set_bind_group(0, &self.uniform_bind_group, &[]);
            pass.draw(0..3, 0..1);

            if self.index_count > 0 {
                pass.set_bind_group(1, &self.identity_object_bg, &[]);
                pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
                pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);

                // 2. Inverted-hull ink outlines (front-face culled).
                pass.set_pipeline(&self.outline_pipeline);
                pass.draw_indexed(0..self.index_count, 0, 0..1);

                // 3. Stepped toon shading pass (back-face culled).
                pass.set_pipeline(&self.toon_pipeline);
                pass.draw_indexed(0..self.index_count, 0, 0..1);
            }

            // 3b. Articulated 7m Tactical Frame sub-meshes & tumbling debris with per-object transform/tint.
            for (i, draw) in frame_draws.iter().enumerate() {
                let rig = match draw.origin_kind.base_rig() {
                    BaseRigLineage::MilitiaGen2 => &self.minuteman_mesh,
                    BaseRigLineage::CrownGen4 => &self.dragoon_mesh,
                };
                let mesh = &rig.parts[draw.part as usize];
                if mesh.index_count == 0 {
                    continue;
                }
                pass.set_bind_group(1, &self.frame_object_bgs[i].1, &[]);
                pass.set_vertex_buffer(0, mesh.vb.slice(..));
                pass.set_index_buffer(mesh.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.outline_pipeline);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                pass.set_pipeline(&self.toon_pipeline);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
            }

            if self.dynamic_outlined.index_count > 0 {
                pass.set_bind_group(1, &self.identity_object_bg, &[]);
                pass.set_vertex_buffer(0, self.dynamic_outlined.vb.slice(..));
                pass.set_index_buffer(
                    self.dynamic_outlined.ib.slice(..),
                    wgpu::IndexFormat::Uint32,
                );
                pass.set_pipeline(&self.outline_pipeline);
                pass.draw_indexed(0..self.dynamic_outlined.index_count, 0, 0..1);
                pass.set_pipeline(&self.toon_pipeline);
                pass.draw_indexed(0..self.dynamic_outlined.index_count, 0, 0..1);
            }

            if self.tracers.index_count > 0 {
                pass.set_bind_group(1, &self.identity_object_bg, &[]);
                pass.set_vertex_buffer(0, self.tracers.vb.slice(..));
                pass.set_index_buffer(self.tracers.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.toon_pipeline);
                pass.draw_indexed(0..self.tracers.index_count, 0, 0..1);
            }

            // 4. Single-pass 1P cockpit canopy frame & damage-driven cracked glass overlay.
            if cockpit_overlay.is_some() {
                pass.set_pipeline(&self.cockpit_pipeline);
                pass.set_bind_group(0, &self.cockpit_bg, &[]);
                pass.draw(0..3, 0..1);
            }
        }

        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let mut pass = pass.forget_lifetime();
            self.egui_renderer
                .render(&mut pass, &paint_jobs, &screen_descriptor);
        }

        self.free_egui_textures(&free_textures);

        self.queue.submit(std::iter::once(encoder.finish()));
        self.queue.present(frame);
        if suboptimal {
            FrameStatus::Reconfigure
        } else {
            FrameStatus::Rendered
        }
    }

    fn free_egui_textures<'a>(&mut self, ids: impl IntoIterator<Item = &'a egui::TextureId>) {
        for id in ids {
            self.egui_renderer.free_texture(id);
        }
    }
}

pub enum FrameStatus {
    Rendered,
    Reconfigure,
    Skipped,
}

fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth_buffer"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn create_object_uniform(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    label: &str,
    model: Mat4,
    tint: [f32; 4],
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let data = ObjectUniforms {
        model: model.to_cols_array_2d(),
        tint,
    };
    let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::bytes_of(&data),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buf.as_entire_binding(),
        }],
    });
    (buf, bg)
}

fn create_frame_gpu_mesh(
    device: &wgpu::Device,
    label: &str,
    proto: &FramePrototype,
) -> FramePrototypeGpuMeshes {
    let parts = std::array::from_fn(|idx| {
        let part = FramePartKind::ALL[idx];
        let mesh = proto.parts.mesh(part);
        let part_label = format!("{label}_{}", part.label());
        let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&part_label),
            contents: bytemuck::cast_slice(&mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&part_label),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        FrameGpuMesh {
            vb,
            ib,
            index_count: mesh.indices.len() as u32,
        }
    });
    FramePrototypeGpuMeshes { parts }
}

fn create_scene_buffers(
    device: &wgpu::Device,
    scene: &SectorScene,
) -> (wgpu::Buffer, wgpu::Buffer, u32) {
    let mut vertices: Vec<SceneVertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for mesh in &scene.meshes {
        let base = vertices.len() as u32;
        vertices.extend_from_slice(&mesh.vertices);
        indices.extend(mesh.indices.iter().map(|i| base + i));
    }
    // Batch all autumn pine/maple foliage instances into the single static scene mesh.
    for tree in &scene.foliage_trees {
        let rot = glam::Quat::from_rotation_y(tree.yaw);
        let s = tree.scale;
        crate::combat_visuals::append_oriented_box(
            &mut vertices,
            &mut indices,
            tree.position + Vec3::Y * (2.6 * s),
            rot,
            Vec3::new(0.32 * s, 2.6 * s, 0.32 * s),
            [0.30, 0.19, 0.12, 1.0],
        );
        let (crown_off, crown_half, crown_col) = match tree.kind {
            TreeKind::Maple => (
                Vec3::Y * (6.2 * s),
                Vec3::new(2.4 * s, 1.9 * s, 2.4 * s),
                [0.68, 0.28, 0.10, 1.0],
            ),
            TreeKind::Pine => (
                Vec3::Y * (6.6 * s),
                Vec3::new(1.7 * s, 2.8 * s, 1.7 * s),
                [0.14, 0.28, 0.16, 1.0],
            ),
        };
        crate::combat_visuals::append_oriented_box(
            &mut vertices,
            &mut indices,
            tree.position + crown_off,
            rot,
            crown_half,
            crown_col,
        );
    }

    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("courtyard_vb"),
        contents: bytemuck::cast_slice(&vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("courtyard_ib"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    (vb, ib, indices.len() as u32)
}

fn create_dynamic_buffers(
    device: &wgpu::Device,
    label: &str,
    vert_cap: usize,
    idx_cap: usize,
) -> (wgpu::Buffer, wgpu::Buffer) {
    let vb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (vert_cap * std::mem::size_of::<SceneVertex>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let ib = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (idx_cap * std::mem::size_of::<u32>()) as u64,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    (vb, ib)
}

fn vertex_buffer_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32x4,
        3 => Float32x3,
    ];
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<SceneVertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRS,
    }
}

fn compile_checked_shader(
    device: &wgpu::Device,
    label: &str,
    source: &str,
) -> Result<wgpu::ShaderModule, String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    if let Some(err) = pollster::block_on(scope.pop()) {
        return Err(format!("WGSL validation error in {label}: {err}"));
    }
    Ok(module)
}

fn build_sky_pipeline(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    wgsl: &str,
) -> Result<wgpu::RenderPipeline, String> {
    let module = compile_checked_shader(device, "sky_crown.wgsl", wgsl)?;
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sky_pipeline_layout"),
        bind_group_layouts: &[Some(bgl)],
        immediate_size: 0,
    });
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sky_pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_sky"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_sky"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    if let Some(err) = pollster::block_on(scope.pop()) {
        return Err(format!("sky pipeline validation error: {err}"));
    }
    Ok(pipeline)
}

fn build_toon_pipelines(
    device: &wgpu::Device,
    frame_bgl: &wgpu::BindGroupLayout,
    object_bgl: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    wgsl: &str,
) -> Result<(wgpu::RenderPipeline, wgpu::RenderPipeline), String> {
    let module = compile_checked_shader(device, "toon_outline.wgsl", wgsl)?;
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("toon_pipeline_layout"),
        bind_group_layouts: &[Some(frame_bgl), Some(object_bgl)],
        immediate_size: 0,
    });
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let toon = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("toon_pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_toon"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(vertex_buffer_layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_toon"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: Some(wgpu::Face::Back),
            front_face: wgpu::FrontFace::Ccw,
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    let outline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("outline_pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_outline"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(vertex_buffer_layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_outline"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: Some(wgpu::Face::Front),
            front_face: wgpu::FrontFace::Ccw,
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    if let Some(err) = pollster::block_on(scope.pop()) {
        return Err(format!("toon/outline pipeline validation error: {err}"));
    }
    Ok((toon, outline))
}

fn build_cockpit_pipeline(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    wgsl: &str,
) -> Result<wgpu::RenderPipeline, String> {
    let module = compile_checked_shader(device, "cockpit_crack.wgsl", wgsl)?;
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("cockpit_pipeline_layout"),
        bind_group_layouts: &[Some(bgl)],
        immediate_size: 0,
    });
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("cockpit_pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_cockpit"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_cockpit"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    if let Some(err) = pollster::block_on(scope.pop()) {
        return Err(format!("cockpit pipeline validation error: {err}"));
    }
    Ok(pipeline)
}
