//! Resolve linear HDR into the display surface before drawing the HUD.
//! Reuse the downsample targets while accumulating the bloom pyramid on the
//! way back up, so no second set of intermediate images is needed.

use super::{HDR_FORMAT, compile_checked_shader};
use crate::graphics::GraphicsSettings;
use wgpu::{
    BindGroup, BindGroupLayout, Buffer, Device, RenderPipeline, Sampler, SurfaceConfiguration,
    TextureView,
};

const LEVELS: usize = 5;
const AO_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;

struct Level {
    output: TextureView,
    input: BindGroup,
}

struct Targets {
    occlusion: TextureView,
    levels: Vec<Level>,
    extract_input: BindGroup,
    composite_input: BindGroup,
}

pub(super) struct PostProcess {
    pub scene: TextureView,
    pub depth: TextureView,
    targets: Targets,
    layout: BindGroupLayout,
    sampler: Sampler,
    options: Buffer,
    extract: RenderPipeline,
    downsample: RenderPipeline,
    upsample: RenderPipeline,
    occlusion: RenderPipeline,
    resolve: RenderPipeline,
}

impl PostProcess {
    pub(super) fn new(device: &Device, config: &SurfaceConfiguration) -> Result<Self, String> {
        let shader = compile_checked_shader(
            device,
            "post.wgsl",
            include_str!("../../../../assets/shaders/post.wgsl"),
        )?;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let bindings = [
            texture,
            texture,
            wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Depth,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            texture,
        ];
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Post inputs"),
            entries: &std::array::from_fn::<_, 6, _>(|i| wgpu::BindGroupLayoutEntry {
                binding: i as u32,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: bindings[i],
                count: None,
            }),
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Post linear clamp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let options = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Post options"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Post layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &'static str, format, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("fullscreen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let add = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::REPLACE,
        };
        let extract = pipeline("extract", HDR_FORMAT, None);
        let downsample = pipeline("downsample", HDR_FORMAT, None);
        let upsample = pipeline("upsample", HDR_FORMAT, Some(add));
        let occlusion = pipeline("occlusion", AO_FORMAT, None);
        let entry = if config.format.is_srgb() {
            "resolve"
        } else {
            "resolve_unorm"
        };
        let resolve = pipeline(entry, config.format, None);
        let (scene, depth, targets) = targets(device, config, &layout, &sampler, &options);
        if let Some(err) = pollster::block_on(scope.pop()) {
            return Err(format!("Post pipeline validation error: {err}"));
        }
        Ok(Self {
            scene,
            depth,
            targets,
            layout,
            sampler,
            options,
            extract,
            downsample,
            upsample,
            occlusion,
            resolve,
        })
    }

    pub(super) fn resize(&mut self, device: &Device, config: &SurfaceConfiguration) {
        (self.scene, self.depth, self.targets) =
            targets(device, config, &self.layout, &self.sampler, &self.options);
    }

    pub(super) fn composite(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
        output: &TextureView,
        settings: GraphicsSettings,
        indoors: bool,
    ) {
        let options = [
            settings.bloom,
            settings.antialiasing,
            settings.grading,
            indoors,
            settings.ambient_occlusion,
            false,
            false,
            false,
        ]
        .map(u32::from);
        queue.write_buffer(&self.options, 0, bytemuck::cast_slice(&options));
        let mut draw = |pipeline: &RenderPipeline, source: &BindGroup, view: &TextureView, load| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Post"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, source, &[]);
            pass.draw(0..3, 0..1);
        };
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        let targets = &self.targets;
        if settings.ambient_occlusion {
            draw(
                &self.occlusion,
                &targets.extract_input,
                &targets.occlusion,
                clear,
            );
        }
        if settings.bloom {
            // Sample the previous output, starting with the full scene.
            let mut input = &targets.extract_input;
            for (i, level) in targets.levels.iter().enumerate() {
                draw(
                    if i == 0 {
                        &self.extract
                    } else {
                        &self.downsample
                    },
                    input,
                    &level.output,
                    clear,
                );
                input = &level.input;
            }
            for pair in targets.levels.windows(2).rev() {
                draw(
                    &self.upsample,
                    &pair[1].input,
                    &pair[0].output,
                    wgpu::LoadOp::Load,
                );
            }
        }
        draw(&self.resolve, &targets.composite_input, output, clear);
    }
}

fn targets(
    device: &Device,
    config: &SurfaceConfiguration,
    layout: &BindGroupLayout,
    sampler: &Sampler,
    options: &Buffer,
) -> (TextureView, TextureView, Targets) {
    let target = |width, height, format| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Linear HDR"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default())
    };
    let mut w = config.width.max(1);
    let mut h = config.height.max(1);
    let scene = target(w, h, HDR_FORMAT);
    let depth = super::create_depth_view(device, w, h);
    let occlusion = target(w.div_ceil(2), h.div_ceil(2), AO_FORMAT);
    let bind = |image: &TextureView, glow: &TextureView, ao: &TextureView| {
        let resources = [
            wgpu::BindingResource::TextureView(image),
            wgpu::BindingResource::TextureView(glow),
            wgpu::BindingResource::Sampler(sampler),
            options.as_entire_binding(),
            wgpu::BindingResource::TextureView(&depth),
            wgpu::BindingResource::TextureView(ao),
        ];
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Post inputs"),
            layout,
            entries: &std::array::from_fn::<_, 6, _>(|i| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: resources[i].clone(),
            }),
        })
    };
    // Extraction and occlusion both write half-size images, so their
    // unused bindings must not reference either destination.
    let extract_input = bind(&scene, &scene, &scene);
    let mut levels = Vec::with_capacity(LEVELS);
    for _ in 0..LEVELS {
        w = w.div_ceil(2);
        h = h.div_ceil(2);
        let output = target(w, h, HDR_FORMAT);
        let input = bind(&output, &scene, &scene);
        levels.push(Level { output, input });
        if w == 1 && h == 1 {
            break;
        }
    }
    let composite_input = bind(&scene, &levels[0].output, &occlusion);
    (
        scene,
        depth,
        Targets {
            levels,
            occlusion,
            extract_input,
            composite_input,
        },
    )
}
