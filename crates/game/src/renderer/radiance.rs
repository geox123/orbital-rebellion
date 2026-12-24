//! Camera-local voxel cone tracing. The texture wraps in all three dimensions:
//! a stationary wall always occupies the same texels, including at coarser LODs.
//! Only the rasterization bounds follow the camera. No history survives a breach.
use super::{
    FrameDrawCall, GpuRenderer, HDR_FORMAT, Vec3, compile_checked_shader, vertex_buffer_layout,
};
use wgpu::{BindGroup, BindGroupLayout, Device, RenderPipeline, TextureView};

const SIZE: [u32; 3] = [128, 64, 128];
// Six signed view directions share a 3D texture. At the coarsest mip,
// the guard strip still has one complete texel on each side of a slab.
const FACES: u32 = 6;
const GUARD: u32 = 1 << (LEVELS - 1);
const SLAB: u32 = SIZE[0] + 2 * GUARD;
const CELLS_PER_METRE: f32 = 2.;
const LEVELS: u32 = 5;
const RASTER: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

pub(super) fn grid(eye: Vec3) -> [f32; 4] {
    let center = (eye * CELLS_PER_METRE).floor();
    (center - Vec3::from_array(SIZE.map(|n| n as f32 * 0.5)))
        .extend(CELLS_PER_METRE)
        .to_array()
}

struct Volume {
    cells: wgpu::Buffer,
    bounds: wgpu::Buffer,
    raster: TextureView,
    inject: BindGroup,
    resolve: BindGroup,
    reductions: Vec<BindGroup>,
}

pub(super) struct Radiance {
    pub(super) view: TextureView,
    pipelines: Option<Pipelines>,
}

struct Pipelines {
    active: Option<Volume>,
    layout: wgpu::PipelineLayout,
    write_layout: BindGroupLayout,
    inject: RenderPipeline,
    resolve: wgpu::ComputePipeline,
    reduce: wgpu::ComputePipeline,
}

fn texture(device: &Device, active: bool) -> wgpu::Texture {
    let [width, height, depth_or_array_layers] = if active {
        [SLAB * FACES, SIZE[1], SIZE[2]]
    } else {
        [1; 3]
    };
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Outgoing light and coverage"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers,
        },
        mip_level_count: if active { LEVELS } else { 1 },
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: HDR_FORMAT,
        usage: if active {
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING
        } else {
            wgpu::TextureUsages::TEXTURE_BINDING
        },
        view_formats: &[],
    })
}

fn pipeline(
    device: &Device,
    layout: &wgpu::PipelineLayout,
    source: &str,
) -> Result<RenderPipeline, String> {
    let source = format!(
        "{source}\n{}",
        include_str!("../../../../assets/shaders/inject.wgsl")
    );
    let module = compile_checked_shader(device, "inject.wgsl", &source)?;
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let raster = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Voxelize scene from three axes"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_inject"),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_buffer_layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_inject"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: RASTER,
                blend: None,
                write_mask: wgpu::ColorWrites::empty(),
            })],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    if let Some(e) = pollster::block_on(scope.pop()) {
        return Err(format!("Voxel lighting: {e}"));
    }
    Ok(raster)
}

fn supported(flags: wgpu::DownlevelFlags) -> bool {
    flags.contains(
        wgpu::DownlevelFlags::FRAGMENT_WRITABLE_STORAGE | wgpu::DownlevelFlags::COMPUTE_SHADERS,
    )
}

impl Radiance {
    pub(super) fn new(
        device: &Device,
        flags: wgpu::DownlevelFlags,
        frame: &BindGroupLayout,
        object: &BindGroupLayout,
        lighting: &BindGroupLayout,
        source: &str,
    ) -> Result<Self, String> {
        let pipelines = if supported(flags) {
            Some(Pipelines::new(device, frame, object, lighting, source)?)
        } else {
            eprintln!(
                "[graphics] Voxel lighting unavailable on this GPU. Ultra retains planar reflections."
            );
            None
        };
        Ok(Self {
            view: texture(device, false).create_view(&Default::default()),
            pipelines,
        })
    }

    pub(super) fn reload(&mut self, device: &Device, source: &str) -> Result<(), String> {
        if let Some(program) = &mut self.pipelines {
            program.inject = pipeline(device, &program.layout, source)?;
        }
        Ok(())
    }
    pub(super) fn available(&self) -> bool {
        self.pipelines.is_some()
    }

    pub(super) fn set_active(&mut self, device: &Device, active: bool) -> bool {
        let Some(program) = &mut self.pipelines else {
            return false;
        };
        if program.active.is_some() == active {
            return false;
        }
        let field = texture(device, active);
        self.view = field.create_view(&Default::default());
        program.active = active.then(|| program.allocate(device, &field));
        true
    }
}

impl Pipelines {
    fn new(
        device: &Device,
        frame: &BindGroupLayout,
        object: &BindGroupLayout,
        lighting: &BindGroupLayout,
        source: &str,
    ) -> Result<Self, String> {
        let write_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Voxel radiance injection"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Voxel raster layout"),
            bind_group_layouts: &[
                Some(frame),
                Some(object),
                Some(lighting),
                Some(&write_layout),
            ],
            immediate_size: 0,
        });
        let inject = pipeline(device, &layout, source)?;
        let shader = compile_checked_shader(
            device,
            "radiance.wgsl",
            include_str!("../../../../assets/shaders/radiance.wgsl"),
        )?;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let compute = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let resolve = compute("unpack_cells");
        let reduce = compute("filter_cells");
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(format!("Voxel filter: {e}"));
        }
        Ok(Self {
            layout,
            write_layout,
            inject,
            resolve,
            reduce,
            active: None,
        })
    }
    fn allocate(&self, device: &Device, field: &wgpu::Texture) -> Volume {
        let cells = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Packed surface emission"),
            size: SIZE.into_iter().product::<u32>() as u64 * 4 * u64::from(FACES),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bounds = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Light field origin and cell scale"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // XZ fills the left half. XY and ZY occupy the upper and lower right.
        let raster = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Three orthographic views"),
                size: wgpu::Extent3d {
                    width: SIZE[0] * 2,
                    height: SIZE[2],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: RASTER,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let inject = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Voxel output"),
            layout: &self.write_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 3,
                resource: cells.as_entire_binding(),
            }],
        });
        let mip = |level| {
            field.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        let levels: Vec<_> = (0..LEVELS).map(mip).collect();
        let bind = |layout: &BindGroupLayout, binding, source, level| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Voxel filtering"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding,
                        resource: source,
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&levels[level as usize]),
                    },
                ],
            })
        };
        let resolve = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Direct lighting and secondary bounce"),
            layout: &self.resolve.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: cells.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&levels[0]),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: bounds.as_entire_binding(),
                },
            ],
        });
        let layout = self.reduce.get_bind_group_layout(0);
        let reductions = (1..LEVELS)
            .map(|l| {
                bind(
                    &layout,
                    1,
                    wgpu::BindingResource::TextureView(&levels[l as usize - 1]),
                    l,
                )
            })
            .collect();
        Volume {
            cells,
            bounds,
            raster,
            inject,
            resolve,
            reductions,
        }
    }
}

impl GpuRenderer {
    pub(super) fn draw_radiance(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        draws: &[FrameDrawCall],
        origin: [f32; 4],
    ) {
        let Some(lighting) = &self.radiance.pipelines else {
            return;
        };
        let Some(field) = &lighting.active else {
            return;
        };
        self.queue
            .write_buffer(&field.bounds, 0, bytemuck::cast_slice(&origin));
        encoder.clear_buffer(&field.cells, 0, None);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("World-space radiance injection"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &field.raster,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&lighting.inject);
        pass.set_bind_group(0, &self.uniform_bind_group, &[]);
        pass.set_bind_group(1, &self.identity_object_bg, &[]);
        pass.set_bind_group(2, &self.lighting.group, &[]);
        pass.set_bind_group(3, &field.inject, &[]);
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
        self.draw_sector_views(&mut pass, 3);
        // Skip the private first-person viewmodel for the same reason we
        // exclude it from the world shadow and planar reflection passes.
        let world = &self.dynamic_outlined;
        if self.world_start < world.index_count {
            pass.set_vertex_buffer(0, world.vb.slice(..));
            pass.set_index_buffer(world.ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(self.world_start..world.index_count, 0, 0..3);
        }
        for (i, draw) in draws.iter().enumerate() {
            let mesh = &self.rig_for(draw.origin_kind).parts[draw.part as usize];
            if mesh.index_count == 0 {
                continue;
            }
            pass.set_bind_group(1, &self.frame_object_bgs[i].1, &[]);
            pass.set_vertex_buffer(0, mesh.vb.slice(..));
            pass.set_index_buffer(mesh.ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.index_count, 0, 0..3);
        }
        drop(pass);
        let mut filter = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Filter voxel light and coverage"),
            ..Default::default()
        });
        for (level, group) in std::iter::once(&field.resolve)
            .chain(&field.reductions)
            .enumerate()
        {
            filter.set_pipeline(if level == 0 {
                &lighting.resolve
            } else {
                &lighting.reduce
            });
            filter.set_bind_group(0, group, &[]);
            // One invocation produces all six faces at level zero. The
            // remaining levels filter the six slabs independently.
            let width = if level == 0 { SLAB } else { FACES * SLAB };
            let [x, y, z] = [width, SIZE[1], SIZE[2]].map(|n| (n >> level).div_ceil(4));
            filter.dispatch_workgroups(x, y, z);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn downlevel_adapters_require_both_injection_and_filtering() {
        use wgpu::DownlevelFlags as F;
        assert!(!supported(F::COMPUTE_SHADERS));
        assert!(!supported(F::FRAGMENT_WRITABLE_STORAGE));
        assert!(supported(F::all()));
    }

    #[test]
    fn signed_light_slabs_have_a_full_wrapped_border_at_every_level() {
        assert_eq!(SLAB, 160);
        assert!(SLAB * FACES <= wgpu::Limits::default().max_texture_dimension_3d);
        for mip in 0..LEVELS {
            let pad = GUARD >> mip;
            let extent = SIZE[0] >> mip;
            assert!(pad >= 1);
            for face in 0..FACES {
                let start = face * (SLAB >> mip);
                let end = (face + 1) * (SLAB >> mip);
                assert_eq!(start + pad + extent + pad, end);
                assert!((start + pad - 1) / (SLAB >> mip) == face);
                assert_eq!((start + pad + extent) / (SLAB >> mip), face);
            }
        }
    }

    #[test]
    fn moving_camera_keeps_world_cells_stable_across_all_mips() {
        let p = Vec3::new(-2.12, 5.75, -0.01);
        let address = |eye: Vec3| {
            let [x, y, z, k] = grid(eye);
            let start = Vec3::new(x, y, z);
            let size = Vec3::from_array(SIZE.map(|d| d as f32));
            let local = (p * k).floor() - start;
            assert!(local.cmpge(Vec3::ZERO).all() && local.cmplt(size).all());
            (start + local).rem_euclid(size)
        };
        for eye in [Vec3::ZERO, Vec3::splat(-0.01), Vec3::new(14.6, 8., -26.)] {
            assert_eq!(address(eye), Vec3::new(123., 11., 127.));
        }
        for (axis, n) in SIZE.into_iter().enumerate() {
            assert!(n.is_multiple_of(1 << (LEVELS - 1)));
            assert_eq!(n, if axis == 1 { 64 } else { 128 });
        }
    }
}
