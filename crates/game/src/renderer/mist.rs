//! Front-to-back light and transmission along the main camera's rays.
//! Rebuild after the shadow maps, so neither camera cuts nor flashes leave trails.
use super::compile_checked_shader;
use wgpu::{Device, TextureFormat, TextureUsages, TextureView, util::DeviceExt};

pub(super) const RANGE: f32 = 132.;
const FIELD: [u32; 3] = [128, 72, 48];
const TILE: u32 = 48;
const FORMAT: TextureFormat = TextureFormat::Rgba16Float;

pub(super) fn supported(adapter: &wgpu::Adapter) -> bool {
    adapter
        .get_downlevel_capabilities()
        .flags
        .contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
        && adapter
            .get_texture_format_features(FORMAT)
            .allowed_usages
            .contains(TextureUsages::STORAGE_BINDING)
}

pub(super) struct Mist {
    pub field: TextureView,
    pub noise: TextureView,
    pub clamp: wgpu::Sampler,
    compute: Option<(wgpu::ComputePipeline, wgpu::BindGroup)>,
}

impl Mist {
    pub fn new(
        device: &Device,
        queue: &wgpu::Queue,
        camera: Option<&wgpu::Buffer>,
        [near, far]: [&TextureView; 2],
        shadow: &wgpu::Sampler,
    ) -> Result<Self, String> {
        let texture = |label, [width, height, depth_or_array_layers]: [u32; 3], format, usage| {
            wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format,
                usage: TextureUsages::TEXTURE_BINDING | usage,
                view_formats: &[],
            }
        };
        let noise = device
            .create_texture_with_data(
                queue,
                &texture(
                    "Tiled moisture",
                    [TILE; 3],
                    TextureFormat::R8Unorm,
                    TextureUsages::empty(),
                ),
                wgpu::util::TextureDataOrder::LayerMajor,
                &moisture(),
            )
            .create_view(&Default::default());
        let clamp = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // Unused bindings still need a valid view on downlevel backends.
        let (size, usage) = if camera.is_some() {
            (FIELD, TextureUsages::STORAGE_BINDING)
        } else {
            ([1; 3], TextureUsages::empty())
        };
        let field = device
            .create_texture(&texture("Integrated air", size, FORMAT, usage))
            .create_view(&Default::default());
        let compute = if let Some(camera) = camera {
            let module = compile_checked_shader(
                device,
                "mist.wgsl",
                include_str!("../../../../assets/shaders/mist.wgsl"),
            )?;
            let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Integrate sun and wet air"),
                layout: None,
                module: &module,
                entry_point: Some("integrate"),
                compilation_options: Default::default(),
                cache: None,
            });
            if let Some(e) = pollster::block_on(scope.pop()) {
                return Err(format!("Atmosphere pipeline: {e}"));
            }
            let repeat = device.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                address_mode_w: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            });
            use wgpu::BindingResource::{Sampler, TextureView as View};
            let inputs = [
                camera.as_entire_binding(),
                View(near),
                View(far),
                Sampler(shadow),
                View(&noise),
                Sampler(&repeat),
                View(&field),
            ];
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Atmosphere inputs"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &std::array::from_fn::<_, 7, _>(|i| wgpu::BindGroupEntry {
                    binding: i as u32,
                    resource: inputs[i].clone(),
                }),
            });
            Some((pipeline, group))
        } else {
            None
        };
        Ok(Self {
            field,
            clamp,
            noise,
            compute,
        })
    }

    pub fn enabled(&self, shadows: u32, grading: bool) -> bool {
        shadows >= 2 && grading && self.compute.is_some()
    }

    pub fn integrate(&self, encoder: &mut wgpu::CommandEncoder) {
        let Some((pipeline, group)) = &self.compute else {
            return;
        };
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Shadowed atmosphere"),
            timestamp_writes: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(FIELD[0].div_ceil(8), FIELD[1].div_ceil(8), 1);
    }
}

// Periodic value noise with independent scales. Generate once, then use
// hardware interpolation for the moving lookups in the air and smoke.
fn lattice([x, y, z]: [u32; 3], period: u32) -> f32 {
    let mut key = (x % period) + period * ((y % period) + period * (z % period));
    key = (key + period * 7919).wrapping_mul(0x9e37_79b9);
    key = (key ^ (key >> 16)).wrapping_mul(0x85eb_ca6b);
    (key >> 8) as f32 / 16_777_216.
}

fn octave(pos: [u32; 3], period: u32) -> f32 {
    let [x, y, z] = pos.map(|v| v * period / TILE);
    let [u, v, w] = pos.map(|s| {
        let t = (s * period % TILE) as f32 / TILE as f32;
        t * t * (3. - 2. * t)
    });
    let along_x = |y, z| lattice([x, y, z], period) * (1. - u) + lattice([x + 1, y, z], period) * u;
    let plane = |z| along_x(y, z) * (1. - v) + along_x(y + 1, z) * v;
    plane(z) * (1. - w) + plane(z + 1) * w
}

fn moisture() -> Vec<u8> {
    let mut data = Vec::with_capacity(TILE.pow(3) as usize);
    for z in 0..TILE {
        for y in 0..TILE {
            for x in 0..TILE {
                let p = [x, y, z];
                let f = 0.56 * octave(p, 4) + 0.29 * octave(p, 8) + 0.15 * octave(p, 16);
                data.push((255. * f).round() as u8);
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moisture_repeats_on_every_axis_with_continuous_edges() {
        for period in [4, 8, 16] {
            for i in 0..TILE {
                let p = [i, (i * 5) % TILE, (i * 7) % TILE];
                for axis in 0..3 {
                    let mut q = p;
                    q[axis] += TILE;
                    assert_eq!(octave(q, period), octave(p, period));
                    q[axis] = TILE - 1;
                    let edge = octave(q, period);
                    q[axis] = 0;
                    assert!((edge - octave(q, period)).abs() < 0.26);
                }
            }
        }
        let field = moisture();
        assert_eq!(field.len(), TILE.pow(3) as usize);
        assert!(field.iter().any(|&s| s < 60) && field.iter().any(|&s| s > 195));
    }
}
