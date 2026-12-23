use std::fs;
use std::path::Path;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use orbital_rebellion_engine::{SceneVertex, SectorScene};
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

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    camera_pos_time: [f32; 4],
    sun_dir_outline: [f32; 4],
    fog_color: [f32; 4],
}

fn pack_uniforms(view_proj: Mat4, eye: Vec3, time_sec: f32) -> FrameUniforms {
    FrameUniforms {
        view_proj: view_proj.to_cols_array_2d(),
        inv_view_proj: view_proj.inverse().to_cols_array_2d(),
        camera_pos_time: [eye.x, eye.y, eye.z, time_sec],
        sun_dir_outline: [SUN_DIR[0], SUN_DIR[1], SUN_DIR[2], OUTLINE_WIDTH],
        fog_color: [FOG_COLOR[0], FOG_COLOR[1], FOG_COLOR[2], 0.0],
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

    sky_pipeline: wgpu::RenderPipeline,
    toon_pipeline: wgpu::RenderPipeline,
    outline_pipeline: wgpu::RenderPipeline,

    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,

    dynamic_outlined_vb: wgpu::Buffer,
    dynamic_outlined_ib: wgpu::Buffer,
    dynamic_outlined_index_count: u32,
    dynamic_outlined_vert_cap: usize,
    dynamic_outlined_idx_cap: usize,

    tracer_vb: wgpu::Buffer,
    tracer_ib: wgpu::Buffer,
    tracer_index_count: u32,
    tracer_vert_cap: usize,
    tracer_idx_cap: usize,

    pub egui_renderer: egui_wgpu::Renderer,
}

impl GpuRenderer {
    pub fn new(
        window: Arc<Window>,
        scene: &SectorScene,
        sky_shader_path: &Path,
        toon_shader_path: &Path,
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

        let initial_uniforms = pack_uniforms(Mat4::IDENTITY, Vec3::ZERO, 0.0);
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

        let sky_wgsl = fs::read_to_string(sky_shader_path)
            .map_err(|e| format!("failed to read {}: {e}", sky_shader_path.display()))?;
        let toon_wgsl = fs::read_to_string(toon_shader_path)
            .map_err(|e| format!("failed to read {}: {e}", toon_shader_path.display()))?;

        let sky_pipeline =
            build_sky_pipeline(&device, &uniform_bind_group_layout, format, &sky_wgsl)?;
        let (toon_pipeline, outline_pipeline) =
            build_toon_pipelines(&device, &uniform_bind_group_layout, format, &toon_wgsl)?;

        let (vertex_buffer, index_buffer, index_count) = create_scene_buffers(&device, scene);
        let dynamic_outlined_vert_cap = 2048;
        let dynamic_outlined_idx_cap = 3072;
        let (dynamic_outlined_vb, dynamic_outlined_ib) = create_dynamic_buffers(
            &device,
            "dynamic_outlined",
            dynamic_outlined_vert_cap,
            dynamic_outlined_idx_cap,
        );
        let tracer_vert_cap = 256;
        let tracer_idx_cap = 384;
        let (tracer_vb, tracer_ib) =
            create_dynamic_buffers(&device, "tracers", tracer_vert_cap, tracer_idx_cap);

        let egui_renderer = egui_wgpu::Renderer::new(
            &device,
            format,
            egui_wgpu::RendererOptions {
                msaa_samples: 1,
                depth_stencil_format: None,
                dithering: true,
                predictable_texture_filtering: false,
            },
        );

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
            sky_pipeline,
            toon_pipeline,
            outline_pipeline,
            vertex_buffer,
            index_buffer,
            index_count,
            dynamic_outlined_vb,
            dynamic_outlined_ib,
            dynamic_outlined_index_count: 0,
            dynamic_outlined_vert_cap,
            dynamic_outlined_idx_cap,
            tracer_vb,
            tracer_ib,
            tracer_index_count: 0,
            tracer_vert_cap,
            tracer_idx_cap,
            egui_renderer,
        })
    }

    pub fn adapter_label(&self) -> &str {
        &self.adapter_label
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
        self.dynamic_outlined_index_count = upload_mesh_buffers(
            &self.device,
            &self.queue,
            "dynamic_outlined",
            outlined_verts,
            outlined_indices,
            &mut self.dynamic_outlined_vb,
            &mut self.dynamic_outlined_ib,
            &mut self.dynamic_outlined_vert_cap,
            &mut self.dynamic_outlined_idx_cap,
        );
        self.tracer_index_count = upload_mesh_buffers(
            &self.device,
            &self.queue,
            "tracers",
            tracer_verts,
            tracer_indices,
            &mut self.tracer_vb,
            &mut self.tracer_ib,
            &mut self.tracer_vert_cap,
            &mut self.tracer_idx_cap,
        );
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
            self.config.format,
            &src,
        )?;
        self.toon_pipeline = toon;
        self.outline_pipeline = outline;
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

    pub fn render_frame(
        &mut self,
        camera: CameraView,
        time_sec: f32,
        egui_output: egui::FullOutput,
        egui_ctx: &egui::Context,
        pixels_per_point: f32,
    ) -> FrameStatus {
        let view_proj = self.view_proj_matrix(camera);
        let uniforms = pack_uniforms(view_proj, camera.eye, time_sec);
        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));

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
                pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
                pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);

                // 2. Inverted-hull ink outlines (front-face culled).
                pass.set_pipeline(&self.outline_pipeline);
                pass.draw_indexed(0..self.index_count, 0, 0..1);

                // 3. Stepped toon shading pass (back-face culled).
                pass.set_pipeline(&self.toon_pipeline);
                pass.draw_indexed(0..self.index_count, 0, 0..1);
            }

            if self.dynamic_outlined_index_count > 0 {
                pass.set_vertex_buffer(0, self.dynamic_outlined_vb.slice(..));
                pass.set_index_buffer(
                    self.dynamic_outlined_ib.slice(..),
                    wgpu::IndexFormat::Uint32,
                );
                pass.set_pipeline(&self.outline_pipeline);
                pass.draw_indexed(0..self.dynamic_outlined_index_count, 0, 0..1);
                pass.set_pipeline(&self.toon_pipeline);
                pass.draw_indexed(0..self.dynamic_outlined_index_count, 0, 0..1);
            }

            if self.tracer_index_count > 0 {
                pass.set_vertex_buffer(0, self.tracer_vb.slice(..));
                pass.set_index_buffer(self.tracer_ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.toon_pipeline);
                pass.draw_indexed(0..self.tracer_index_count, 0, 0..1);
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

#[allow(clippy::too_many_arguments)]
fn upload_mesh_buffers(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    verts: &[SceneVertex],
    indices: &[u32],
    vb: &mut wgpu::Buffer,
    ib: &mut wgpu::Buffer,
    vert_cap: &mut usize,
    idx_cap: &mut usize,
) -> u32 {
    if indices.is_empty() || verts.is_empty() {
        return 0;
    }
    if verts.len() > *vert_cap || indices.len() > *idx_cap {
        *vert_cap = verts.len().next_power_of_two().max(*vert_cap * 2);
        *idx_cap = indices.len().next_power_of_two().max(*idx_cap * 2);
        let (new_vb, new_ib) = create_dynamic_buffers(device, label, *vert_cap, *idx_cap);
        *vb = new_vb;
        *ib = new_ib;
    }
    queue.write_buffer(vb, 0, bytemuck::cast_slice(verts));
    queue.write_buffer(ib, 0, bytemuck::cast_slice(indices));
    indices.len() as u32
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
    bgl: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    wgsl: &str,
) -> Result<(wgpu::RenderPipeline, wgpu::RenderPipeline), String> {
    let module = compile_checked_shader(device, "toon_outline.wgsl", wgsl)?;
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("toon_pipeline_layout"),
        bind_group_layouts: &[Some(bgl)],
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
