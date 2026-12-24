//! Mirror the Sector about the wet ground or local waterline. High uses
//! a half-resolution approximation. Ultra reuses the forward materials.
//! Transparent texels on High leave room for the sky in the wet surface shader.

use super::{
    DEPTH_FORMAT, FrameDrawCall, FrameUniforms, GpuRenderer, HDR_FORMAT, Mat4, Vec3,
    compile_checked_shader, create_depth_view, vertex_buffer_layout,
};
use wgpu::{BindGroupLayout, Device, SurfaceConfiguration};

const LEVELS: usize = 4;

/// One mirror can cover the Fort terrace or the Atlantic. Fade through
/// environment lighting so no reflected object slides between the planes.
pub(super) fn plane(eye: Vec3, water_level: f32) -> (f32, f32) {
    if water_level >= -1.0 {
        return (water_level, 1.0);
    }
    let coast = eye.x.abs().max(eye.z.abs());
    let offset = coast - 37.0;
    let height = if offset < 0.0 { 0.0 } else { water_level };
    let t = (offset.abs() / 4.0).min(1.0);
    (height, t * t * (3.0 - 2.0 * t))
}

struct Targets {
    pyramid: wgpu::TextureView,
    levels: [wgpu::TextureView; LEVELS],
    sources: [wgpu::BindGroup; LEVELS - 1],
    depth: wgpu::TextureView,
}

pub(super) struct Reflection {
    pub layout: BindGroupLayout,
    pub group: wgpu::BindGroup,
    empty: wgpu::TextureView,
    indirect_group: wgpu::BindGroup,
    volume_sampler: wgpu::Sampler,
    enhanced: bool,
    targets: Targets,
    reduce: wgpu::RenderPipeline,
    camera: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}

// Keep the reduction kernel centered at a texel junction on every level.
// Limit the mirror cost at desktop sizes.
fn mirror_extent(w: u32, h: u32, enhanced: bool) -> (u32, u32) {
    let (max_w, max_h, scale) = if enhanced {
        (2560, 1440, 1.0_f32)
    } else {
        (1280, 720, 0.5_f32)
    };
    let scale = scale
        .min(max_w as f32 / w.max(1) as f32)
        .min(max_h as f32 / h.max(1) as f32);
    let align = |n: u32| {
        ((n as f32 * scale).ceil() as u32)
            .max(1)
            .next_multiple_of(1 << (LEVELS - 1))
    };
    (align(w).min(max_w), align(h).min(max_h))
}

fn targets(
    device: &Device,
    config: &SurfaceConfiguration,
    reduce: &wgpu::RenderPipeline,
    enhanced: bool,
) -> Targets {
    let (width, height) = mirror_extent(config.width, config.height, enhanced);
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Wet surface reflection"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: LEVELS as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HDR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let levels = std::array::from_fn(|i| {
        color.create_view(&wgpu::TextureViewDescriptor {
            base_mip_level: i as u32,
            mip_level_count: Some(1),
            ..Default::default()
        })
    });
    let filter = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("Reflection box filter"),
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let source_layout = reduce.get_bind_group_layout(0);
    let sources = std::array::from_fn(|i| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Reflection mip source"),
            layout: &source_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&levels[i]),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&filter),
                },
            ],
        })
    });
    Targets {
        pyramid: color.create_view(&Default::default()),
        levels,
        sources,
        depth: create_depth_view(device, width, height),
    }
}

fn radiance_group(
    device: &Device,
    layout: &BindGroupLayout,
    mirror: &wgpu::TextureView,
    volume: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    // The tiled material sampler repeats. Mirror taps must stop at the
    // edge even when a stretched highlight straddles two mip levels.
    let edge = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("Planar mirror clamp"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Reflected radiance"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(mirror),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(volume),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(&edge),
            },
        ],
    })
}

impl Reflection {
    pub(super) fn new(
        device: &Device,
        frame_layout: &BindGroupLayout,
        object_layout: &BindGroupLayout,
        lighting_layout: &BindGroupLayout,
        config: &SurfaceConfiguration,
        volume: &wgpu::TextureView,
    ) -> Result<Self, String> {
        let shader = compile_checked_shader(
            device,
            "reflection.wgsl",
            &super::scene_shader(include_str!("../../../../assets/shaders/reflection.wgsl").into()),
        )?;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let binding = |binding, view_dimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Planar reflection and indirect light"),
            entries: &[
                binding(0, wgpu::TextureViewDimension::D2),
                binding(1, wgpu::TextureViewDimension::D3),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                // The injection pipeline uses binding 3 for its storage buffer.
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let reduce = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Filter reflected radiance and coverage"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_reduce"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_reduce"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let targets = targets(device, config, &reduce, false);
        let volume_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Toroidal radiance volume"),
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            anisotropy_clamp: 1,
            ..Default::default()
        });
        let group = radiance_group(device, &layout, &targets.pyramid, volume, &volume_sampler);
        // The forward material needs the radiance volume in the mirrored
        // view too. Give it a zero texture in place of its own destination.
        let empty = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("No recursive reflection"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HDR_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let indirect_group = radiance_group(device, &layout, &empty, volume, &volume_sampler);
        let camera = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Mirrored camera"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::UNIFORM,
            mapped_at_creation: false,
        });
        let camera_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Mirrored camera"),
            layout: frame_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        // The mirror pass never binds the texture it is currently writing.
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Reflection pass layout"),
            bind_group_layouts: &[
                Some(frame_layout),
                Some(object_layout),
                Some(lighting_layout),
            ],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Wet surface reflection"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_reflection"),
                compilation_options: Default::default(),
                buffers: &[Some(vertex_buffer_layout())],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_reflection"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                // Mirroring the camera reverses the winding of every triangle.
                cull_mode: Some(wgpu::Face::Front),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        if let Some(err) = pollster::block_on(scope.pop()) {
            return Err(format!("Reflection pipeline validation error: {err}"));
        }
        Ok(Self {
            layout,
            group,
            empty,
            indirect_group,
            volume_sampler,
            enhanced: false,
            targets,
            reduce,
            camera,
            camera_group,
            pipeline,
        })
    }

    pub(super) fn resize(
        &mut self,
        device: &Device,
        config: &SurfaceConfiguration,
        volume: &wgpu::TextureView,
    ) {
        self.targets = targets(device, config, &self.reduce, self.enhanced);
        self.group = radiance_group(
            device,
            &self.layout,
            &self.targets.pyramid,
            volume,
            &self.volume_sampler,
        );
    }

    pub(super) fn set_enhanced(
        &mut self,
        device: &Device,
        config: &SurfaceConfiguration,
        enhanced: bool,
        volume: &wgpu::TextureView,
        volume_changed: bool,
    ) {
        if self.enhanced != enhanced {
            self.enhanced = enhanced;
            self.resize(device, config, volume);
        } else if volume_changed {
            self.group = radiance_group(
                device,
                &self.layout,
                &self.targets.pyramid,
                volume,
                &self.volume_sampler,
            );
        }
        if volume_changed {
            self.indirect_group = radiance_group(
                device,
                &self.layout,
                &self.empty,
                volume,
                &self.volume_sampler,
            );
        }
    }
}

fn reflected(mut frame: FrameUniforms) -> FrameUniforms {
    // Only the main camera owns the integrated sightlines. A reflected
    // segment starts at the waterline and uses the analytic height model.
    frame.mist = [0.; 4];
    let height = frame.weather[1];
    let reflection =
        Mat4::from_translation(Vec3::Y * (height * 2.)) * Mat4::from_scale(Vec3::new(1., -1., 1.));
    frame.view_proj = (Mat4::from_cols_array_2d(&frame.view_proj) * reflection).to_cols_array_2d();
    frame.inv_view_proj =
        (reflection * Mat4::from_cols_array_2d(&frame.inv_view_proj)).to_cols_array_2d();
    frame.camera_pos_time[1] = 2. * height - frame.camera_pos_time[1];
    if frame.ultra[0] > 0.5 {
        // The reflected eye reverses triangle winding. Flip clip X too so
        // the standard forward pipeline can keep back-face culling. Undo
        // that X flip when sampling the mirror in surface.wgsl.
        let flip = Mat4::from_scale(Vec3::new(-1., 1., 1.));
        frame.view_proj = (flip * Mat4::from_cols_array_2d(&frame.view_proj)).to_cols_array_2d();
        frame.inv_view_proj =
            (Mat4::from_cols_array_2d(&frame.inv_view_proj) * flip).to_cols_array_2d();
        frame.sun_dir_reflect[3] = 0.;
        frame.ultra[2] = 1.;
    } else {
        // The simpler mirror shader reads the clip height in this channel.
        frame.sun_dir_reflect[3] = height;
    }
    frame
}

impl GpuRenderer {
    pub(super) fn draw_reflection(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        uniforms: FrameUniforms,
        draws: &[FrameDrawCall],
    ) {
        let mirror = &self.reflection;
        self.queue
            .write_buffer(&mirror.camera, 0, bytemuck::bytes_of(&reflected(uniforms)));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Planar reflections"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &mirror.targets.levels[0],
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &mirror.targets.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &mirror.camera_group, &[]);
        if mirror.enhanced {
            // Keep the Crown Ring, storm flashes and sky color aligned
            // with the reflected camera even in gaps between buildings.
            pass.set_pipeline(&self.sky_pipeline);
            pass.set_bind_group(1, &self.lighting.group, &[]);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.surface_pipeline);
            pass.set_bind_group(3, &mirror.indirect_group, &[]);
        } else {
            pass.set_pipeline(&mirror.pipeline);
        }
        pass.set_bind_group(2, &self.lighting.group, &[]);
        if self.index_count > 0 {
            pass.set_bind_group(1, &self.identity_object_bg, &[]);
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            self.draw_sector(&mut pass);
        }
        for (i, draw) in draws.iter().enumerate() {
            let prototype = self.rig_for(draw.origin_kind);
            let part = &prototype.parts[draw.part as usize];
            if part.index_count == 0 {
                continue;
            }
            pass.set_bind_group(1, &self.frame_object_bgs[i].1, &[]);
            pass.set_vertex_buffer(0, part.vb.slice(..));
            pass.set_index_buffer(part.ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..part.index_count, 0, 0..1);
        }
        self.draw_world_details(&mut pass);
        if mirror.enhanced {
            pass.set_bind_group(1, &self.identity_object_bg, &[]);
            if self.tracers.index_count > 0 {
                pass.set_vertex_buffer(0, self.tracers.vb.slice(..));
                pass.set_index_buffer(self.tracers.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..self.tracers.index_count, 0, 0..1);
            }
            if uniforms.weather[2] > 0.5 && self.particles.index_count > 0 {
                pass.set_pipeline(&self.particle_pipeline);
                pass.set_vertex_buffer(0, self.particles.vb.slice(..));
                pass.set_index_buffer(self.particles.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..self.particles.index_count, 0, 0..1);
            }
        }
        drop(pass);

        // Every source view is restricted to the preceding level. The full
        // pyramid is sampled only after all three filter passes have finished.
        for (i, source) in mirror.targets.sources.iter().enumerate() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Reflection mip"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &mirror.targets.levels[i + 1],
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&mirror.reduce);
            pass.set_bind_group(0, source, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

#[test]
fn fort_reflections_fade_without_moving_the_waterline() {
    for direction in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
        let sample = |distance: f32| plane(direction * distance + Vec3::Y * 3., -4.75);
        assert_eq!(sample(33.), (0., 1.));
        assert_eq!(sample(35.), (0., 0.5));
        assert_eq!(sample(37.).1, 0.);
        assert_eq!(sample(39.), (-4.75, 0.5));
        assert_eq!(sample(41.), (-4.75, 1.));
        for i in 0..=100 {
            let (height, weight) = sample(32. + i as f32 * 0.1);
            assert!(height == 0. || height == -4.75);
            assert!((0.0..=1.0).contains(&weight));
        }
    }
    for height in [0., -0.15] {
        assert_eq!(plane(Vec3::X * 37., height), (height, 1.));
    }
}

#[test]
fn reflection_mips_have_exact_two_by_two_footprints() {
    assert_eq!(mirror_extent(1, 1, false), (8, 8));
    assert_eq!(mirror_extent(1600, 900, false), (800, 456));
    assert_eq!(mirror_extent(3840, 2160, false), (1280, 720));
    for (w, h) in [(1365, 767), (3440, 1440), (4198, 1200), (960, 1920)] {
        let (x, y) = mirror_extent(w, h, false);
        assert!(x <= 1280 && y <= 720);
        assert!(x.is_multiple_of(8) && y.is_multiple_of(8));
    }
}

#[test]
fn ultra_preserves_pixel_density_to_a_1440p_budget() {
    assert_eq!(mirror_extent(1, 1, true), (8, 8));
    assert_eq!(mirror_extent(1600, 900, true), (1600, 904));
    assert_eq!(mirror_extent(1920, 1080, true), (1920, 1080));
    assert_eq!(mirror_extent(3840, 2160, true), (2560, 1440));
    assert_eq!(mirror_extent(5120, 1440, true), (2560, 720));
    assert_eq!(mirror_extent(1440, 2880, true), (720, 1440));
}

#[test]
fn ultra_keeps_winding_and_aligns_waterline_after_lookup_flip() {
    let eye = Vec3::new(-2.3, 4.4, 8.0);
    let view = glam::camera::rh::view::look_to_mat4(eye, -eye.normalize(), Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(1.2, 1.6, 0.1, 400.0);
    let mut camera = super::pack_uniforms(proj * view, eye, 1., 0.);
    camera.ultra[0] = 1.;
    camera.mist = [1., 1., 132., -4.75];
    camera.sun_dir_reflect[3] = 1.;
    for h in [0., -0.15, -4.75] {
        camera.weather[1] = h;
        let mirror = reflected(camera);
        assert_eq!(mirror.mist, [0.; 4]);
        assert_eq!(mirror.sun_dir_reflect[3], 0.);
        assert_eq!(mirror.ultra[2], 1.);
        let vp = Mat4::from_cols_array_2d(&mirror.view_proj);
        let inv = Mat4::from_cols_array_2d(&mirror.inv_view_proj);
        assert!((vp * inv).abs_diff_eq(Mat4::IDENTITY, 2e-4));
        assert!(vp.determinant() * (proj * view).determinant() > 0.);
        let p = Vec3::new(1.6, h, -5.);
        let unflipped = vp.project_point3(p) * Vec3::new(-1., 1., 1.);
        assert!(unflipped.abs_diff_eq((proj * view).project_point3(p), 1e-5));
    }
}

#[test]
fn mirrored_projection_meets_world_at_the_puddle_surface() {
    let eye = Vec3::new(-2.3, 4.4, 8.0);
    let view = glam::camera::rh::view::look_to_mat4(eye, -eye.normalize(), Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(1.2, 1.6, 0.1, 400.0);
    let camera = super::pack_uniforms(proj * view, eye, 1.0, 0.0);
    let mirror = reflected(camera);
    let vp = Mat4::from_cols_array_2d(&mirror.view_proj);
    let inv = Mat4::from_cols_array_2d(&mirror.inv_view_proj);
    for p in [Vec3::ZERO, Vec3::new(1.8, 0.0, -3.0)] {
        assert!((vp * p.extend(1.0)).abs_diff_eq(proj * view * p.extend(1.0), 1e-5));
    }
    assert!(vp.project_point3(Vec3::Y).y < 0.0);
    assert!((vp * inv).abs_diff_eq(Mat4::IDENTITY, 1e-4));
    for water_y in [-0.15, -4.75] {
        let mut lowered = camera;
        lowered.weather[1] = water_y;
        let view_proj = Mat4::from_cols_array_2d(&reflected(lowered).view_proj);
        let p = Vec3::new(0.22, water_y, -8.).extend(1.);
        assert!((view_proj * p).abs_diff_eq(proj * view * p, 1e-5));
    }
}
