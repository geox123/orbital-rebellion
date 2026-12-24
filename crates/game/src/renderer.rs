use std::fs;
use std::path::Path;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use orbital_rebellion_engine::{
    BaseRigLineage, FrameModelKind, FramePartKind, FramePrototype, SceneVertex, SectorScene,
};
use wgpu::util::DeviceExt;
use winit::window::Window;

mod capture;
mod finish;
mod lighting;
mod mist;
mod post;
mod radiance;
mod reflection;
pub(crate) mod rigid;
mod rubble;
mod upload;
mod water;
mod wind;
use crate::graphics::GraphicsSettings;
use lighting::{FAR_SIZE, Lighting, NEAR_SIZE, light_matrix};
use rigid::JOINTS;

const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
use capture::{capture_frame, write_capture};

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SUN_DIR: [f32; 3] = [-0.54, 0.72, -0.46];
const FOG_COLOR: [f32; 3] = [0.56, 0.57, 0.62];

#[derive(Clone, Copy)]
pub struct CameraView {
    pub eye: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

#[derive(Clone, Copy)]
pub struct FrameDrawCall {
    pub stride: Option<crate::motion::Stride>,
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
    pub capture: bool,
    pub movie: Option<&'a mut std::fs::File>,
    pub indoors: bool,
    pub graphics: GraphicsSettings,
    pub camera: CameraView,
    pub time_sec: f32,
    pub lights: [PulseBank; 2],
    pub weather_lights: crate::atmosphere::WeatherLights,
    pub impacts: crate::water_impacts::Uniforms,
    pub frame_draws: &'a [FrameDrawCall],
    pub cockpit_overlay: Option<CockpitOverlayState>,
    pub storm_flagship_factor: f32,
    pub egui_output: egui::FullOutput,
    pub egui_ctx: &'a egui::Context,
    pub pixels_per_point: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
pub(crate) struct PulseLight {
    origin_radius: [f32; 4],
    radiance: [f32; 4],
}

/// Keep exhaust and impact priorities separate. A new muzzle flash
/// should never switch off the Pilots' nearby engine lighting.
#[derive(Clone, Copy, Default)]
pub(crate) struct PulseBank([PulseLight; 4]);

impl PulseBank {
    pub fn include(&mut self, eye: Vec3, position: Vec3, radius: f32, color: Vec3) {
        let distance = position.distance_squared(eye);
        let Some(slot) = self.0.iter().position(|light| {
            let current = glam::Vec4::from_array(light.origin_radius);
            current.w == 0. || distance < current.truncate().distance_squared(eye)
        }) else {
            return;
        };
        self.0[slot..].rotate_right(1);
        self.0[slot] = PulseLight {
            origin_radius: position.extend(radius).to_array(),
            radiance: color.extend(0.).to_array(),
        };
    }
}

#[test]
fn nearby_flashes_keep_a_stable_order_when_distances_tie() {
    let mut bank = PulseBank::default();
    for d in [4., 5., 2., -2., 1., 6.] {
        bank.include(Vec3::ZERO, Vec3::Z * d, 2., Vec3::ONE);
    }
    assert_eq!(
        bank.0.map(|light| light.origin_radius[2]),
        [1., 2., -2., 4.]
    );
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    camera_pos_time: [f32; 4],
    sun_dir_reflect: [f32; 4],
    fog_color: [f32; 4],
    lighting: [f32; 4],
    mist: [f32; 4],
    shadows: [[[f32; 4]; 4]; 2],
    weather_lights: crate::atmosphere::WeatherLights,
    lights: [PulseLight; 8],
    contacts: [[f32; 4]; 8],
    weather: [f32; 4],
    lamps: [[f32; 4]; 8],
    soles: [[f32; 4]; 32],
    sky_sh: [[f32; 4]; 9],
    sconces: [[f32; 4]; 12],
    ultra: [f32; 4],
    volume: [f32; 4],
    impacts: crate::water_impacts::Uniforms,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ObjectUniforms {
    model: [[f32; 4]; 4],
    tint: [f32; 4],
    gait: [f32; 4],
    joints: [[[f32; 4]; 4]; JOINTS],
}

impl ObjectUniforms {
    // The active pose only reads its own prefix. A static draw or a
    // six-joint Chassis need not resend a full field uniform palette.
    fn active_bytes(&self, count: usize) -> &[u8] {
        let len = std::mem::offset_of!(Self, joints) + std::mem::size_of_val(&self.joints[..count]);
        &bytemuck::bytes_of(self)[..len]
    }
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

impl FrameGpuMesh {
    fn upload(device: &wgpu::Device, vertices: &[SceneVertex], indices: &[u32]) -> Self {
        Self {
            vb: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("resident_vertices"),
                contents: bytemuck::cast_slice(vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            ib: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("resident_indices"),
                contents: bytemuck::cast_slice(indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
            index_count: indices.len() as u32,
        }
    }
}

struct FramePrototypeGpuMeshes {
    parts: [FrameGpuMesh; 8],
}

fn pack_uniforms(
    view_proj: Mat4,
    eye: Vec3,
    time_sec: f32,
    storm_flagship_factor: f32,
) -> FrameUniforms {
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
        sun_dir_reflect: [SUN_DIR[0], SUN_DIR[1], SUN_DIR[2], 0.0],
        fog_color: fog,
        lighting: [0.0; 4],
        mist: [0.; 4],
        shadows: [Mat4::IDENTITY.to_cols_array_2d(); 2],
        weather_lights: Default::default(),
        lights: Default::default(),
        contacts: [[0.; 4]; 8],
        weather: [0.; 4],
        lamps: [[0.; 4]; 8],
        soles: [[0.; 4]; 32],
        sky_sh: [[0.; 4]; 9],
        sconces: [[0.; 4]; 12],
        ultra: [0.; 4],
        volume: [0.; 4],
        impacts: Default::default(),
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
        let vb = dynamic_buffer::<SceneVertex>(device, label, vert_cap, wgpu::BufferUsages::VERTEX);
        let ib = dynamic_buffer::<u32>(device, label, idx_cap, wgpu::BufferUsages::INDEX);
        Self {
            label,
            vb,
            ib,
            index_count: 0,
            vert_cap,
            idx_cap,
        }
    }

    fn prepare(&mut self, device: &wgpu::Device, vertices: usize, indices: usize) -> bool {
        if indices == 0 || vertices == 0 {
            self.index_count = 0;
            return false;
        }
        if vertices > self.vert_cap {
            self.vert_cap = vertices.next_power_of_two();
            self.vb = dynamic_buffer::<SceneVertex>(
                device,
                self.label,
                self.vert_cap,
                wgpu::BufferUsages::VERTEX,
            );
        }
        if indices > self.idx_cap {
            self.idx_cap = indices.next_power_of_two();
            self.ib =
                dynamic_buffer::<u32>(device, self.label, self.idx_cap, wgpu::BufferUsages::INDEX);
        }
        self.index_count = u32::try_from(indices).expect("dynamic mesh index count");
        true
    }

    fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        verts: &[SceneVertex],
        indices: &[u32],
    ) {
        if self.prepare(device, verts.len(), indices.len()) {
            queue.write_buffer(&self.vb, 0, bytemuck::cast_slice(verts));
            queue.write_buffer(&self.ib, 0, bytemuck::cast_slice(indices));
        }
    }
}

pub struct GpuRenderer {
    surface: wgpu::Surface<'static>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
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
    surface_pipeline: wgpu::RenderPipeline,
    cockpit_pipeline: wgpu::RenderPipeline,

    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,

    cover_ranges: Vec<CoverRange>,
    debris: crate::fracture::DebrisWorld,
    minuteman_mesh: FramePrototypeGpuMeshes,
    dragoon_mesh: FramePrototypeGpuMeshes,
    bodies: [Option<FramePrototypeGpuMeshes>; 8],

    dynamic_outlined: DynamicMeshBuffer,
    rigid: rigid::Batch,
    world_start: u32,
    tracers: DynamicMeshBuffer,
    particles: DynamicMeshBuffer,
    particle_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    lighting: Lighting,
    sconces: Vec<lighting::Lantern>,
    reflection: reflection::Reflection,
    radiance: radiance::Radiance,
    water_level: f32,
    lamps: [[f32; 4]; 8],
    post: post::PostProcess,

    pip_uniform_buffer: wgpu::Buffer,
    pip_uniform_bg: wgpu::BindGroup,
    pip_view: wgpu::TextureView,
    pip_depth_view: wgpu::TextureView,
    pip_texture_id: egui::TextureId,

    pub egui_renderer: egui_wgpu::Renderer,
}

fn choose_present_mode(available: &[wgpu::PresentMode], benchmark: bool) -> wgpu::PresentMode {
    use wgpu::PresentMode::{Fifo, Immediate, Mailbox};
    if benchmark {
        for mode in [Immediate, Mailbox] {
            if available.contains(&mode) {
                return mode;
            }
        }
    }
    if available.contains(&Fifo) {
        Fifo
    } else {
        available[0]
    }
}

#[test]
fn only_benchmark_runs_prefer_uncapped_presentation() {
    use wgpu::PresentMode::{Fifo, Immediate, Mailbox};
    let all = [Fifo, Mailbox, Immediate];
    assert_eq!(choose_present_mode(&all, false), Fifo);
    assert_eq!(choose_present_mode(&all, true), Immediate);
    assert_eq!(choose_present_mode(&all[..2], true), Mailbox);
    assert_eq!(choose_present_mode(&all[..1], true), Fifo);
}

impl GpuRenderer {
    pub fn new(
        window: Arc<Window>,
        scene: &SectorScene,
        minuteman: &FramePrototype,
        dragoon: &FramePrototype,
        [sky_shader_path, surface_shader_path, cockpit_shader_path]: [&Path; 3],
        benchmark: bool,
    ) -> Result<Self, String> {
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);

        // The default instance also initializes OpenGL on Vulkan and DX12
        // systems. Keep that driver unloaded unless the native backends fail.
        let connect = |backends| {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            let surface = instance
                .create_surface(Arc::clone(&window))
                .map_err(|e| format!("create_surface failed: {e}"))?;
            let adapter =
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: Some(&surface),
                    force_fallback_adapter: false,
                    apply_limit_buckets: false,
                }))
                .map_err(|e| format!("no compatible GPU adapter found: {e}"))?;
            Ok::<_, String>((surface, adapter))
        };
        let (surface, adapter) = connect(wgpu::Backends::PRIMARY).or_else(|error| {
            if wgpu::Instance::enabled_backend_features().intersects(wgpu::Backends::GL) {
                connect(wgpu::Backends::GL)
                    .map_err(|fallback| format!("{error}. OpenGL fallback: {fallback}"))
            } else {
                Err(error)
            }
        })?;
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
        let present_mode = choose_present_mode(&caps.present_modes, benchmark);

        let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        if std::env::var_os("ORBITAL_CAPTURE").is_some()
            || std::env::var_os("ORBITAL_MOVIE").is_some()
        {
            if !caps.usages.contains(wgpu::TextureUsages::COPY_SRC) {
                return Err("This adapter cannot capture the game surface".into());
            }
            usage |= wgpu::TextureUsages::COPY_SRC;
        }
        let config = wgpu::SurfaceConfiguration {
            usage,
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
        let (_, identity_object_bg) = create_object_uniform(
            &device,
            &object_bgl,
            "identity_object",
            Mat4::IDENTITY,
            [1.0; 4],
        );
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
        let surface_wgsl = fs::read_to_string(surface_shader_path)
            .map_err(|e| format!("failed to read {}: {e}", surface_shader_path.display()))?;
        let surface_wgsl = scene_shader(surface_wgsl);
        let cockpit_wgsl = fs::read_to_string(cockpit_shader_path)
            .map_err(|e| format!("failed to read {}: {e}", cockpit_shader_path.display()))?;

        let post = post::PostProcess::new(&device, &config)?;
        let textures = sky_shader_path
            .parent()
            .and_then(Path::parent)
            .ok_or("Invalid shader asset root")?
            .join("textures");
        let models = crate::chassis::load(&textures.join("../models"))?;
        let lighting = Lighting::new(
            &device,
            &queue,
            &uniform_bind_group_layout,
            mist::supported(&adapter).then_some(&uniform_buffer),
            [minuteman, dragoon],
            &textures,
            &models,
        )?;
        let mut bodies = std::array::from_fn(|_| None);
        for model in models {
            bodies[model.id] = Some(FramePrototypeGpuMeshes {
                parts: model.parts.map(|part| {
                    let buffer = |data, usage| {
                        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("Frame socket"),
                            contents: data,
                            usage,
                        })
                    };
                    FrameGpuMesh {
                        vb: buffer(
                            bytemuck::cast_slice(&part.vertices),
                            wgpu::BufferUsages::VERTEX,
                        ),
                        ib: buffer(
                            bytemuck::cast_slice(&part.indices),
                            wgpu::BufferUsages::INDEX,
                        ),
                        index_count: part.indices.len() as u32,
                    }
                }),
            });
        }
        let radiance = radiance::Radiance::new(
            &device,
            adapter.get_downlevel_capabilities().flags,
            &uniform_bind_group_layout,
            &object_bgl,
            &lighting.layout,
            &surface_wgsl,
        )?;
        let reflection = reflection::Reflection::new(
            &device,
            &uniform_bind_group_layout,
            &object_bgl,
            &lighting.layout,
            &config,
            &radiance.view,
        )?;
        let format = HDR_FORMAT;
        let sky_pipeline = build_sky_pipeline(
            &device,
            &uniform_bind_group_layout,
            &lighting.layout,
            format,
            &sky_wgsl,
        )?;
        let (surface_pipeline, shadow_pipeline, particle_pipeline) = build_surface_pipelines(
            &device,
            &uniform_bind_group_layout,
            &object_bgl,
            &lighting.layout,
            &reflection.layout,
            format,
            &surface_wgsl,
        )?;
        let cockpit_pipeline =
            build_cockpit_pipeline(&device, &cockpit_bgl, format, &cockpit_wgsl)?;

        let (vertex_buffer, index_buffer, index_count, cover_ranges) =
            create_scene_buffers(&device, scene);
        let minuteman_mesh = create_frame_gpu_mesh(&device, "minuteman_7m", minuteman);
        let dragoon_mesh = create_frame_gpu_mesh(&device, "royal_dragoon_7m", dragoon);
        let dynamic_outlined = DynamicMeshBuffer::new(&device, "dynamic_outlined", 2048, 3072);
        let particles = DynamicMeshBuffer::new(&device, "particles", 2048, 3072);
        let tracers = DynamicMeshBuffer::new(&device, "tracers", 256, 384);

        let mut egui_renderer = egui_wgpu::Renderer::new(
            &device,
            config.format,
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

        let rigid = rigid::Batch::new(&device);
        Ok(Self {
            surface,
            device,
            queue,
            config,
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
            surface_pipeline,
            cockpit_pipeline,
            vertex_buffer,
            index_buffer,
            index_count,
            cover_ranges,
            debris: crate::fracture::DebrisWorld::new(scene),
            minuteman_mesh,
            dragoon_mesh,
            bodies,
            dynamic_outlined,
            rigid,
            world_start: 0,
            tracers,
            particles,
            particle_pipeline,
            shadow_pipeline,
            lighting,
            reflection,
            radiance,
            water_level: water::level(scene),
            lamps: lighting::streetlamps(scene),
            sconces: lighting::lanterns(scene),
            post,
            pip_uniform_buffer,
            pip_uniform_bg,
            pip_view,
            pip_depth_view,
            pip_texture_id,
            egui_renderer,
        })
    }

    pub fn present_mode(&self) -> wgpu::PresentMode {
        self.config.present_mode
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
        let mut uniforms = pack_uniforms(proj * view, camera.eye, time_sec, 0.0);
        uniforms.sky_sh = self.lighting.sky_sh;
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
            pass.set_bind_group(1, &self.lighting.group, &[]);
            pass.draw(0..3, 0..1);
            pass.set_bind_group(2, &self.lighting.group, &[]);
            pass.set_bind_group(3, &self.reflection.group, &[]);
            if self.index_count > 0 {
                pass.set_bind_group(1, &self.identity_object_bg, &[]);
                pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
                pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.surface_pipeline);
                self.draw_sector(&mut pass);
            }
            for (i, draw) in frame_draws.iter().enumerate() {
                let rig = self.rig_for(draw.origin_kind);
                let mesh = &rig.parts[draw.part as usize];
                if mesh.index_count == 0 {
                    continue;
                }
                pass.set_bind_group(1, &self.frame_object_bgs[i].1, &[]);
                pass.set_vertex_buffer(0, mesh.vb.slice(..));
                pass.set_index_buffer(mesh.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.surface_pipeline);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
            }
            pass.set_pipeline(&self.surface_pipeline);
            self.draw_world_details(&mut pass);
            if self.tracers.index_count > 0 {
                pass.set_bind_group(1, &self.identity_object_bg, &[]);
                pass.set_vertex_buffer(0, self.tracers.vb.slice(..));
                pass.set_index_buffer(self.tracers.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.surface_pipeline);
                pass.draw_indexed(0..self.tracers.index_count, 0, 0..1);
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
    }

    fn rig_for(&self, kind: FrameModelKind) -> &FramePrototypeGpuMeshes {
        self.bodies
            .get(kind as usize)
            .and_then(Option::as_ref)
            .unwrap_or(match kind.base_rig() {
                BaseRigLineage::MilitiaGen2 => &self.minuteman_mesh,
                BaseRigLineage::CrownGen4 => &self.dragoon_mesh,
            })
    }

    pub fn set_broken_cover(
        &mut self,
        broken: &[orbital_rebellion_engine::BrokenCover],
        meshes: &mut crate::combat_visuals::DynamicMeshes,
        eye: Vec3,
        quality: u32,
        chassis: Option<Vec3>,
    ) {
        self.debris.advance(
            broken,
            chassis,
            self.cover_ranges
                .iter_mut()
                .filter_map(|r| Some((r.name, r.structure.as_mut()?))),
        );
        for range in &mut self.cover_ranges {
            let hit = broken.iter().find(|b| b.name == range.name);
            range.broken = hit.is_some();
            if let (Some(structure), Some(c)) = (&range.structure, hit) {
                if structure.frozen() {
                    let rubble = range.rubble.get_or_insert_with(|| {
                        rubble::Rubble::freeze(&self.device, meshes, |m| structure.geometry(m, c))
                    });
                    // Geometry before this structure can change every frame.
                    rubble.before = meshes.outlined_indices.len() as u32;
                } else {
                    range.rubble = None;
                    structure.geometry(meshes, c);
                }
                structure.effects(meshes, c, eye, quality);
            } else {
                range.rubble = None;
            }
        }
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
                joints: {
                    let mut palette = [[[0.; 4]; 4]; JOINTS];
                    palette[..6].copy_from_slice(
                        &draw
                            .stride
                            .unwrap_or_default()
                            .matrices(draw.origin_kind.base_rig()),
                    );
                    palette
                },
                gait: [if draw.stride.is_some() { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            };
            self.queue
                .write_buffer(&self.frame_object_bgs[i].0, 0, obj.active_bytes(6));
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.post.resize(&self.device, &self.config);
        self.reflection
            .resize(&self.device, &self.config, &self.radiance.view);
    }

    pub fn upload_scene(&mut self, scene: &SectorScene) {
        self.water_level = water::level(scene);
        self.lamps = lighting::streetlamps(scene);
        self.sconces = lighting::lanterns(scene);
        let (vb, ib, count, ranges) = create_scene_buffers(&self.device, scene);
        self.vertex_buffer = vb;
        self.index_buffer = ib;
        self.index_count = count;
        self.cover_ranges = ranges;
        self.debris = crate::fracture::DebrisWorld::new(scene);
    }

    pub fn upload_dynamic_meshes(
        &mut self,
        meshes: &crate::combat_visuals::DynamicMeshes,
        equipment: &[crate::frame_visuals::EquipmentBatch],
        insert_at: usize,
        pool: Option<&rayon::ThreadPool>,
    ) {
        self.rigid.update(
            &self.device,
            &self.queue,
            &self.object_bgl,
            meshes
                .soldiers
                .iter()
                .flatten()
                .chain(equipment.iter().filter_map(|batch| batch.pack.as_ref())),
        );
        self.world_start = meshes.world_start;
        debug_assert!(equipment.is_empty() || insert_at >= self.world_start as usize);
        self.dynamic_outlined.upload_outlined(
            &self.device,
            &self.queue,
            upload::Outline {
                vertices: &meshes.outlined_verts,
                indices: &meshes.outlined_indices,
                equipment,
                insert_at,
            },
            pool,
        );
        self.tracers.upload(
            &self.device,
            &self.queue,
            &meshes.tracer_verts,
            &meshes.tracer_indices,
        );
        self.particles.upload(
            &self.device,
            &self.queue,
            &meshes.particle_verts,
            &meshes.particle_indices,
        );
    }

    pub fn reload_sky_shader(&mut self, path: &Path) -> Result<(), String> {
        let src = fs::read_to_string(path).map_err(|e| format!("read sky shader: {e}"))?;
        let pipeline = build_sky_pipeline(
            &self.device,
            &self.uniform_bind_group_layout,
            &self.lighting.layout,
            HDR_FORMAT,
            &src,
        )?;
        self.sky_pipeline = pipeline;
        Ok(())
    }

    pub fn reload_surface_shader(&mut self, path: &Path) -> Result<(), String> {
        let src = fs::read_to_string(path).map_err(|e| format!("read lit shader: {e}"))?;
        let src = scene_shader(src);
        let (lit, shadow, particle) = build_surface_pipelines(
            &self.device,
            &self.uniform_bind_group_layout,
            &self.object_bgl,
            &self.lighting.layout,
            &self.reflection.layout,
            HDR_FORMAT,
            &src,
        )?;
        self.radiance.reload(&self.device, &src)?;
        self.surface_pipeline = lit;
        self.shadow_pipeline = shadow;
        self.particle_pipeline = particle;
        Ok(())
    }

    pub fn reload_cockpit_shader(&mut self, path: &Path) -> Result<(), String> {
        let src = fs::read_to_string(path).map_err(|e| format!("read cockpit shader: {e}"))?;
        let pipeline = build_cockpit_pipeline(&self.device, &self.cockpit_bgl, HDR_FORMAT, &src)?;
        self.cockpit_pipeline = pipeline;
        Ok(())
    }

    pub fn view_proj_matrix(&self, camera: CameraView) -> Mat4 {
        let aspect = (self.config.width as f32 / self.config.height.max(1) as f32).max(0.1);
        let proj =
            glam::camera::rh::proj::directx::perspective(72.0_f32.to_radians(), aspect, 0.1, 400.0);
        let (sin_y, cos_y) = camera.yaw.sin_cos();
        let (sin_p, cos_p) = camera.pitch.sin_cos();
        let forward = Vec3::new(-sin_y * cos_p, sin_p, -cos_y * cos_p).normalize_or(Vec3::NEG_Z);
        let up = glam::Quat::from_axis_angle(forward, camera.roll) * Vec3::Y;
        let view = glam::camera::rh::view::look_to_mat4(camera.eye, forward, up);
        proj * view
    }

    pub fn render_frame(&mut self, params: RenderFrameParams<'_>) -> FrameStatus {
        let RenderFrameParams {
            capture,
            movie,
            indoors,
            graphics,
            camera,
            time_sec,
            frame_draws,
            lights,
            weather_lights,
            impacts,
            cockpit_overlay,
            egui_output,
            egui_ctx,
            pixels_per_point,
            storm_flagship_factor,
        } = params;
        let view_proj = self.view_proj_matrix(camera);
        let mut uniforms = pack_uniforms(view_proj, camera.eye, time_sec, storm_flagship_factor);
        let enhanced = graphics.reflections && graphics.enhanced_reflections;
        let indirect = graphics.global_illumination && self.radiance.available();
        let changed = self.radiance.set_active(&self.device, enhanced || indirect);
        self.reflection.set_enhanced(
            &self.device,
            &self.config,
            enhanced && !indoors,
            &self.radiance.view,
            changed,
        );
        uniforms.ultra = [
            f32::from(enhanced),
            f32::from(indirect),
            0.,
            f32::from(self.radiance.available()),
        ];
        uniforms.volume = radiance::grid(camera.eye);
        uniforms.impacts = impacts;
        uniforms.weather_lights = weather_lights;
        // High still takes only the nearest flash and engine. The same
        // two slots lead the extended list for both mirror shaders.
        uniforms.lights = std::array::from_fn(|i| lights[i % 2].0[i / 2]);
        uniforms.sky_sh = self.lighting.sky_sh;
        if graphics.shadows > 0 {
            uniforms.lamps = self.lamps;
            let active = self.sconces.iter().filter(|l| {
                !l.cover.is_some_and(|name| {
                    self.cover_ranges.iter().any(|r| r.name == name && r.broken)
                })
            });
            for (slot, light) in uniforms.sconces.iter_mut().zip(active) {
                *slot = light.center.extend(4.62).to_array();
            }
        }
        let (mirror_y, mirror_weight) = reflection::plane(camera.eye, self.water_level);
        uniforms.weather = [
            self.water_level,
            mirror_y,
            graphics.particles as f32,
            f32::from(u8::from(graphics.grading)),
        ];
        if graphics.ambient_occlusion {
            for ((contact, soles), draw) in uniforms
                .contacts
                .iter_mut()
                .zip(uniforms.soles.as_chunks_mut::<4>().0)
                .zip(
                    frame_draws
                        .iter()
                        .filter(|d| d.part == FramePartKind::TorsoAndLegs),
                )
            {
                let feet = draw.model.w_axis.truncate();
                *contact = feet.extend(1.).to_array();
                soles.copy_from_slice(
                    &draw
                        .stride
                        .unwrap_or_default()
                        .sole_capsules(draw.origin_kind, draw.model),
                );
            }
        }
        let sun = if indoors {
            Vec3::new(-0.36, 0.88, 0.48)
        } else {
            Vec3::from_array(SUN_DIR)
        }
        .normalize();
        let shadow_quality = graphics.shadows.min(if indoors { 1 } else { 3 });
        if self.lighting.mist.enabled(shadow_quality, graphics.grading) {
            uniforms.mist = [
                1. / self.config.width as f32,
                1. / self.config.height as f32,
                mist::RANGE,
                self.water_level,
            ];
        }
        uniforms.sun_dir_reflect[..3].copy_from_slice(&sun.to_array());
        uniforms.sun_dir_reflect[3] = if graphics.reflections && !indoors {
            mirror_weight
        } else {
            0.0
        };
        uniforms.lighting = [
            if indoors { 1.0 } else { 0.0 },
            shadow_quality as f32,
            f32::from(graphics.armor_detail),
            f32::from(graphics.surface_depth),
        ];
        let center = if indoors { Vec3::Y * 3.0 } else { camera.eye };
        uniforms.shadows = [
            light_matrix(center, sun, if indoors { 14.0 } else { 32.0 }, NEAR_SIZE)
                .to_cols_array_2d(),
            light_matrix(center, sun, 135.0, FAR_SIZE).to_cols_array_2d(),
        ];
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

        self.draw_shadows(&mut encoder, uniforms, frame_draws);
        if uniforms.mist[2] > 0. {
            self.lighting.mist.integrate(&mut encoder);
        }
        self.draw_radiance(&mut encoder, frame_draws, uniforms.volume);
        if uniforms.sun_dir_reflect[3] > 0.0 {
            self.draw_reflection(&mut encoder, uniforms, frame_draws);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.post.scene,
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
                    view: &self.post.depth,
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
            pass.set_bind_group(1, &self.lighting.group, &[]);
            pass.draw(0..3, 0..1);
            pass.set_bind_group(2, &self.lighting.group, &[]);
            pass.set_bind_group(3, &self.reflection.group, &[]);

            if self.index_count > 0 {
                pass.set_bind_group(1, &self.identity_object_bg, &[]);
                pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
                pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);

                // Outdoor surfaces and foundry fixtures.
                pass.set_pipeline(&self.surface_pipeline);
                self.draw_sector(&mut pass);
            }

            // 3b. Articulated 7m Tactical Frame sub-meshes & tumbling debris with per-object transform/tint.
            for (i, draw) in frame_draws.iter().enumerate() {
                let rig = self.rig_for(draw.origin_kind);
                let mesh = &rig.parts[draw.part as usize];
                if mesh.index_count == 0 {
                    continue;
                }
                pass.set_bind_group(1, &self.frame_object_bgs[i].1, &[]);
                pass.set_vertex_buffer(0, mesh.vb.slice(..));
                pass.set_index_buffer(mesh.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.surface_pipeline);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
            }

            pass.set_pipeline(&self.surface_pipeline);
            self.rigid.draw(&mut pass, 1);
            self.draw_details(&mut pass, 0, 1);

            if self.tracers.index_count > 0 {
                pass.set_bind_group(1, &self.identity_object_bg, &[]);
                pass.set_vertex_buffer(0, self.tracers.vb.slice(..));
                pass.set_index_buffer(self.tracers.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.surface_pipeline);
                pass.draw_indexed(0..self.tracers.index_count, 0, 0..1);
            }

            if graphics.particles > 0 && self.particles.index_count != 0 {
                pass.set_pipeline(&self.particle_pipeline);
                pass.set_bind_group(1, &self.identity_object_bg, &[]);
                pass.set_vertex_buffer(0, self.particles.vb.slice(..));
                pass.set_index_buffer(self.particles.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..self.particles.index_count, 0, 0..1);
            }

            // 4. Single-pass 1P cockpit canopy frame & damage-driven cracked glass overlay.
            if cockpit_overlay.is_some() {
                pass.set_pipeline(&self.cockpit_pipeline);
                pass.set_bind_group(0, &self.cockpit_bg, &[]);
                pass.draw(0..3, 0..1);
            }
        }

        {
            self.post
                .composite(&mut encoder, &self.queue, &color_view, graphics, indoors);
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

        let still = capture
            .then(|| std::env::var_os("ORBITAL_CAPTURE"))
            .flatten();
        if movie.is_some() || still.is_some() {
            let readback = capture_frame(&self.device, &mut encoder, &frame.texture);
            self.queue.submit(std::iter::once(encoder.finish()));
            write_capture(
                &self.device,
                &self.config,
                readback,
                still.as_deref().map(Path::new),
                movie,
            )
            .expect("failed to save smoke test capture");
        } else {
            self.queue.submit(std::iter::once(encoder.finish()));
        }
        self.queue.present(frame);
        if suboptimal {
            FrameStatus::Reconfigure
        } else {
            FrameStatus::Rendered
        }
    }

    fn draw_shadows(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        mut uniforms: FrameUniforms,
        draws: &[FrameDrawCall],
    ) {
        let indoors = uniforms.lighting[0] > 0.5;
        for (i, cascade) in self
            .lighting
            .cascades
            .iter()
            .take((uniforms.lighting[1] as usize).min(2))
            .enumerate()
        {
            uniforms.view_proj = uniforms.shadows[i];
            self.queue
                .write_buffer(&cascade.buffer, 0, bytemuck::bytes_of(&uniforms));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Shadow casters"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &cascade.depth,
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
            pass.set_pipeline(&self.shadow_pipeline);
            pass.set_bind_group(0, &cascade.group, &[]);
            // The inspection lamps are below the roof. Only the Chassis occludes their key light.
            if !indoors {
                pass.set_bind_group(1, &self.identity_object_bg, &[]);
                pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
                pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                self.draw_sector(&mut pass);
            }
            for (j, draw) in draws.iter().enumerate() {
                let rig = self.rig_for(draw.origin_kind);
                let mesh = &rig.parts[draw.part as usize];
                pass.set_bind_group(1, &self.frame_object_bgs[j].1, &[]);
                pass.set_vertex_buffer(0, mesh.vb.slice(..));
                pass.set_index_buffer(mesh.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
            }
            self.draw_world_details(&mut pass);
        }
    }

    /// The main pass also draws the Pilot's viewmodel. All other cameras
    /// and shadow maps see only the world-space part of the dynamic batch.
    fn draw_world_details(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.rigid.draw(pass, 1);
        self.draw_details(pass, self.world_start, 1);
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
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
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
        joints: [[[0.0; 4]; 4]; JOINTS],
        gait: [0.0; 4],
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
        let mut vertices = mesh.vertices.clone();
        if lighting::has_atlas(proto) {
            let id = match proto.kind.base_rig() {
                BaseRigLineage::MilitiaGen2 => 11,
                BaseRigLineage::CrownGen4 => 12,
            };
            for vertex in &mut vertices {
                vertex.material_id = id;
                vertex.color = [1.0; 4];
            }
        }
        let part_label = format!("{label}_{}", part.label());
        let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&part_label),
            contents: bytemuck::cast_slice(&vertices),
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

struct CoverRange {
    structure: Option<crate::fracture::Structure>,
    rubble: Option<rubble::Rubble>,
    name: &'static str,
    indices: std::ops::Range<u32>,
    broken: bool,
}
impl GpuRenderer {
    fn draw_sector(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.draw_sector_views(pass, 1);
    }

    fn draw_sector_views(&self, pass: &mut wgpu::RenderPass<'_>, count: u32) {
        pass.draw_indexed(0..self.index_count, 0, 0..count);
        for item in &self.cover_ranges {
            if !item.broken {
                pass.draw_indexed(item.indices.clone(), 0, 0..count);
            }
        }
    }
}

fn create_scene_buffers(
    device: &wgpu::Device,
    scene: &SectorScene,
) -> (wgpu::Buffer, wgpu::Buffer, u32, Vec<CoverRange>) {
    let mut breakable = std::collections::BTreeMap::<&'static str, Vec<u32>>::new();
    let vegetation = wind::Vegetation::measure(&scene.meshes);
    let mut vertices: Vec<SceneVertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for mesh in &scene.meshes {
        if mesh.name.starts_with("BreachHouse") {
            continue;
        } // Collider only, Cooperage is the hollow exterior.
        if water::append(mesh, &mut vertices, &mut indices) {
            continue;
        }
        let base = vertices.len() as u32;
        let material_id = lighting::surface_kind(mesh.material_name.as_deref().unwrap_or_default());
        vertices.extend(
            mesh.vertices
                .iter()
                .map(|v| SceneVertex { material_id, ..*v }),
        );
        vegetation.apply(mesh, material_id, &mut vertices[base as usize..]);
        if material_id == 23 {
            lighting::sash_coordinates(
                mesh.material_name.as_deref().unwrap_or_default(),
                &mut vertices[base as usize..],
                &mesh.indices,
            );
        }
        for tri in mesh.indices.as_chunks::<3>().0 {
            let dst = match crate::fracture::cover_at(mesh, tri) {
                Some(name) => breakable.entry(name).or_default(),
                None => &mut indices,
            };
            dst.extend(tri.iter().map(|i| base + i));
        }
    }
    let count = indices.len() as u32;
    let cover = breakable
        .into_iter()
        .map(|(name, tri)| {
            let first = indices.len() as u32;
            let structure = crate::fracture::Structure::bake(name, &vertices, &tri);
            indices.extend(tri);
            CoverRange {
                structure,
                rubble: None,
                name,
                indices: first..indices.len() as u32,
                broken: false,
            }
        })
        .collect();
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
    (vb, ib, count, cover)
}

fn dynamic_buffer<T>(
    device: &wgpu::Device,
    label: &str,
    capacity: usize,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (capacity * size_of::<T>()) as u64,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn scene_shader(source: String) -> String {
    let mut source = wind::shader(source);
    source.push('\n');
    source.push_str(include_str!("../../../assets/shaders/pose.wgsl"));
    source
}

fn vertex_buffer_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32x4,
        3 => Float32x3,
        4 => Float32x2,
        5 => Uint32,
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
    lighting_bgl: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    wgsl: &str,
) -> Result<wgpu::RenderPipeline, String> {
    let module = compile_checked_shader(device, "sky_crown.wgsl", wgsl)?;
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sky_pipeline_layout"),
        bind_group_layouts: &[Some(bgl), Some(lighting_bgl)],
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

fn build_surface_pipelines(
    device: &wgpu::Device,
    frame_bgl: &wgpu::BindGroupLayout,
    object_bgl: &wgpu::BindGroupLayout,
    lighting_bgl: &wgpu::BindGroupLayout,
    reflection_bgl: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    wgsl: &str,
) -> Result<
    (
        wgpu::RenderPipeline,
        wgpu::RenderPipeline,
        wgpu::RenderPipeline,
    ),
    String,
> {
    let module = compile_checked_shader(device, "surface.wgsl", wgsl)?;
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("surface_pipeline_layout"),
        bind_group_layouts: &[
            Some(frame_bgl),
            Some(object_bgl),
            Some(lighting_bgl),
            Some(reflection_bgl),
        ],
        immediate_size: 0,
    });
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Shadow layout"),
        bind_group_layouts: &[Some(frame_bgl), Some(object_bgl)],
        immediate_size: 0,
    });
    let shadow = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Directional depth"),
        layout: Some(&shadow_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_shadow"),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_buffer_layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_shadow"),
            compilation_options: Default::default(),
            targets: &[],
        }),
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 1.6,
                clamp: 0.0,
            },
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let particle = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Lit particles"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_surface"),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_buffer_layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_particle"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let lit = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("surface_pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_surface"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(vertex_buffer_layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_surface"),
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
    if let Some(err) = pollster::block_on(scope.pop()) {
        return Err(format!("surface pipeline validation error: {err}"));
    }
    Ok((lit, shadow, particle))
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
