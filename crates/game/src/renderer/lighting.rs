//! Shared, read-only resources for the main camera and tactical preview.
use super::{DEPTH_FORMAT, FramePrototype, FrameUniforms, Mat4, Vec3};
use std::path::Path;
use wgpu::util::DeviceExt;

pub(super) const NEAR_SIZE: u32 = 1536;
pub(super) const FAR_SIZE: u32 = 1024;

/// Keep in sync with the material selectors in surface.wgsl.
pub(super) fn surface_kind(name: &str) -> u32 {
    match name
        .split('_')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "brick" => 1,
        "cobble" => 2,
        "timber" => 3,
        "stone" => 4,
        "shingle" => 5,
        "grass" => 6,
        "dirt" => 7,
        "light" => 8,
        "water" => 9,
        "leaves" => 10,
        "blades" => 13,
        "clerestoryglass" => 14,
        "siding" => 22,
        "glass" => 23,
        "metal" => 24,
        "burlap" => 25,
        _ => 0,
    }
}

// The upper and lower sashes form one window. Each is a rectangular
// quad, so either triangle gives its full bounds. Ignore fanlights and
// any clipped fragments that no longer span a complete pane.
pub(super) fn sash_coordinates(
    name: &str,
    vertices: &mut [orbital_rebellion_engine::SceneVertex],
    indices: &[u32],
) {
    let offset = match name {
        "glass_upper" | "glass_smoked" | "glass_lit_upper" => 0.47,
        "glass_lower" | "glass_lit_lower" => -0.47,
        _ => return,
    };
    for tri in indices.as_chunks::<3>().0 {
        let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| Vec3::from(vertices[i as usize].position));
        let lo = a.min(b).min(c);
        let hi = a.max(b).max(c);
        let size = hi - lo;
        let width = size.x.hypot(size.z);
        if (width - 1.115).abs() > 0.01 || (size.y - 0.94).abs() > 0.01 {
            continue;
        }
        let center = (lo + hi) * 0.5;
        for &i in tri {
            let vertex = &mut vertices[i as usize];
            let normal = Vec3::from(vertex.normal);
            let along = Vec3::Y.cross(normal).normalize_or_zero();
            let q = Vec3::from(vertex.position) - center;
            vertex.uv = [q.dot(along), q.y + offset];
        }
    }
}

/// Group the six bright faces of each freestanding streetlamp around its
/// actual imported centre. The lamp posts are fixed even after a breach.
pub(super) fn streetlamps(scene: &super::SectorScene) -> [[f32; 4]; 8] {
    let mut groups = Vec::<(Vec3, u32)>::new();
    for mesh in &scene.meshes {
        if mesh.material_name.as_deref() != Some("light_hot") {
            continue;
        }
        for v in &mesh.vertices {
            let point = Vec3::from_array(v.position);
            if !(3.1..3.4).contains(&point.y) {
                continue;
            }
            if let Some((center, count)) = groups
                .iter_mut()
                .find(|(center, _)| center.distance_squared(point) < 0.49)
            {
                *count += 1;
                *center += (point - *center) / *count as f32;
            } else {
                groups.push((point, 1));
            }
        }
    }
    let mut lights = [[0.; 4]; 8];
    for (slot, (point, _)) in lights.iter_mut().zip(groups.iter().filter(|g| g.1 >= 12)) {
        *slot = point.extend(7.5).to_array();
    }
    lights
}

/// Wall-mounted lamp cases are smaller than the freestanding lamp heads.
/// Keep the cover tag so their light disappears when its wall is breached.
pub(super) struct Lantern {
    pub center: Vec3,
    pub cover: Option<&'static str>,
}

pub(super) fn lanterns(scene: &super::SectorScene) -> Vec<Lantern> {
    let mut lamps = Vec::new();
    for mesh in &scene.meshes {
        if mesh.material_name.as_deref() != Some("light_lamp") {
            continue;
        }
        let mut boxes = Vec::<(Vec3, Vec3, Option<&'static str>)>::new();
        for tri in mesh.indices.as_chunks::<3>().0 {
            let anchor = Vec3::from(mesh.vertices[tri[0] as usize].position);
            let found = boxes
                .iter_mut()
                .find(|(lo, hi, _)| anchor.distance_squared((*lo + *hi) * 0.5) < 0.36);
            let (min, max, _) = if let Some(b) = found {
                b
            } else {
                boxes.push((anchor, anchor, crate::fracture::cover_at(mesh, tri)));
                boxes.last_mut().unwrap()
            };
            for &i in tri {
                let p = Vec3::from(mesh.vertices[i as usize].position);
                *min = min.min(p);
                *max = max.max(p);
            }
        }
        for (lo, hi, cover) in boxes {
            let size = hi - lo;
            if (size.y - 0.36).abs() < 0.015 && (size.x.max(size.z) - 0.23).abs() < 0.018 {
                lamps.push(Lantern {
                    center: (lo + hi) * 0.5,
                    cover,
                });
            }
        }
    }
    lamps
}

/// Align the projected origin to the shadow texel grid to avoid crawling when walking.
pub(super) fn light_matrix(center: Vec3, dir: Vec3, radius: f32, size: u32) -> Mat4 {
    let view = glam::camera::rh::view::look_to_mat4(center + dir * 210.0, -dir, Vec3::Y);
    let proj =
        glam::camera::rh::proj::directx::orthographic(-radius, radius, -radius, radius, 1.0, 420.0);
    let mut vp = proj * view;
    let scale = size as f32 * 0.5;
    vp.w_axis.x = (vp.w_axis.x * scale).round() / scale;
    vp.w_axis.y = (vp.w_axis.y * scale).round() / scale;
    vp
}

pub(super) struct Cascade {
    pub depth: wgpu::TextureView,
    pub buffer: wgpu::Buffer,
    pub group: wgpu::BindGroup,
}

impl Cascade {
    fn new(device: &wgpu::Device, frame_layout: &wgpu::BindGroupLayout, size: u32) -> Self {
        let depth = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Directional shadow"),
                size: wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Light-space camera"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Light-space uniforms"),
            layout: frame_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        Self {
            depth,
            buffer,
            group,
        }
    }
}

pub(super) struct Lighting {
    pub cascades: [Cascade; 2],
    pub mist: super::mist::Mist,
    pub sky_sh: SkyIrradiance,
    pub layout: wgpu::BindGroupLayout,
    pub group: wgpu::BindGroup,
}

impl Lighting {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame_layout: &wgpu::BindGroupLayout,
        camera: Option<&wgpu::Buffer>,
        [militia, crown]: [&FramePrototype; 2],
        textures: &Path,
        bodies: &[crate::chassis::Body],
    ) -> Result<Self, String> {
        use wgpu::{
            BindingResource, BindingType, FilterMode, SamplerBindingType, TextureSampleType,
        };
        let cascades = [NEAR_SIZE, FAR_SIZE].map(|size| Cascade::new(device, frame_layout, size));
        let texture = |sample_type| BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let atlas = texture(TextureSampleType::Float { filterable: true });
        let shadow = texture(TextureSampleType::Depth);
        let layers = BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        };
        let volume = BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D3,
            multisampled: false,
        };
        let bindings = [
            atlas,
            atlas,
            BindingType::Sampler(SamplerBindingType::Filtering),
            shadow,
            shadow,
            BindingType::Sampler(SamplerBindingType::Comparison),
            layers,
            layers,
            atlas,
            atlas,
            atlas,
            layers,
            volume,
            BindingType::Sampler(SamplerBindingType::Filtering),
            volume,
        ];
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Armor and shadow layout"),
            entries: &std::array::from_fn::<_, 15, _>(|i| wgpu::BindGroupLayoutEntry {
                binding: i as u32,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: bindings[i],
                count: None,
            }),
        });
        let armor_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            // Retain the short axis of oblique footprints on paving and wet timber.
            anisotropy_clamp: 4,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });
        let depth_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let militia = upload_atlas(device, queue, militia);
        let crown = upload_atlas(device, queue, crown);
        let color = load_surfaces(device, queue, textures, false)?;
        let normal = load_surfaces(device, queue, textures, true)?;
        let (sky, sky_sh) = load_sky(device, queue, textures)?;
        let field = crate::combat_visuals::infantry::field::load(
            &textures.join("../models/militia_field.glb"),
            false,
        )?;
        let field = upload_rgba(device, queue, field);
        let pilot = crate::combat_visuals::infantry::field::load(
            &textures.join("../models/crown_pilot.glb"),
            true,
        )?;
        let pilot = upload_rgba(device, queue, pilot);
        let frames = upload_bodies(device, queue, bodies);
        let mist = super::mist::Mist::new(
            device,
            queue,
            camera,
            [&cascades[0].depth, &cascades[1].depth],
            &depth_sampler,
        )?;
        let resources = [
            BindingResource::TextureView(&militia),
            BindingResource::TextureView(&crown),
            BindingResource::Sampler(&armor_sampler),
            BindingResource::TextureView(&cascades[0].depth),
            BindingResource::TextureView(&cascades[1].depth),
            BindingResource::Sampler(&depth_sampler),
            BindingResource::TextureView(&color),
            BindingResource::TextureView(&normal),
            BindingResource::TextureView(&sky),
            BindingResource::TextureView(&field),
            BindingResource::TextureView(&pilot),
            BindingResource::TextureView(&frames),
            BindingResource::TextureView(&mist.field),
            BindingResource::Sampler(&mist.clamp),
            BindingResource::TextureView(&mist.noise),
        ];
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Armor and shadow samplers"),
            layout: &layout,
            entries: &std::array::from_fn::<_, 15, _>(|i| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: resources[i].clone(),
            }),
        });
        Ok(Self {
            cascades,
            mist,
            sky_sh,
            layout,
            group,
        })
    }
}

pub(super) fn has_atlas(proto: &FramePrototype) -> bool {
    use gltf::image::Format::*;
    proto
        .albedo
        .as_ref()
        .is_some_and(|img| matches!(img.format, R8G8B8 | R8G8B8A8))
}

fn upload_atlas(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    proto: &FramePrototype,
) -> wgpu::TextureView {
    let rgba = if let Some(img) = &proto.albedo
        && has_atlas(proto)
    {
        let (w, h) = (img.width, img.height);
        if img.format == gltf::image::Format::R8G8B8 {
            image::DynamicImage::ImageRgb8(
                image::RgbImage::from_raw(w, h, img.pixels.clone()).unwrap(),
            )
            .into_rgba8()
        } else {
            image::RgbaImage::from_raw(w, h, img.pixels.clone()).unwrap()
        }
    } else {
        image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4]))
    };
    upload_rgba(device, queue, rgba)
}

fn upload_rgba(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut rgba: image::RgbaImage,
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width: rgba.width(),
        height: rgba.height(),
        depth_or_array_layers: 1,
    };
    let mip_level_count = 1 + size.width.min(size.height).ilog2();
    let mut levels = Vec::with_capacity(rgba.len() * 4 / 3);
    levels.extend_from_slice(&rgba);
    for _ in 1..mip_level_count {
        rgba = image::imageops::thumbnail(&rgba, rgba.width() / 2, rgba.height() / 2);
        levels.extend_from_slice(&rgba);
    }
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("Frame base color"),
                size,
                mip_level_count,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &levels,
        )
        .create_view(&Default::default())
}

// Same order as the surface layers in the world shader.
const MATERIALS: [&str; 8] = [
    "brick_wall_001",
    "cobblestone_pavement",
    "wood_planks",
    "old_stone_wall",
    "grey_roof_tiles",
    "withered_grass",
    "brown_mud_leaves_01",
    "rusty_metal_02",
];

fn upload_bodies(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    bodies: &[crate::chassis::Body],
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Frame livery"),
        size: wgpu::Extent3d {
            width: 2048,
            height: 2048,
            depth_or_array_layers: 8,
        },
        mip_level_count: 12,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for body in bodies {
        let mut tile = if body.atlas.dimensions() == (2048, 2048) {
            body.atlas.clone()
        } else {
            image::imageops::thumbnail(&body.atlas, 2048, 2048)
        };
        for mip_level in 0..12 {
            let width = 2048 >> mip_level;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: body.id as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                tile.as_raw(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width,
                    height: width,
                    depth_or_array_layers: 1,
                },
            );
            if width > 1 {
                tile = image::imageops::thumbnail(&tile, width / 2, width / 2);
            }
        }
    }
    texture.create_view(&Default::default())
}

// Pack the five photographed surfaces into the existing two arrays.
// The diffuse array uses sRGB, but alpha is linear. The normal array
// holds XY, cavity visibility and height, all linear. No extra bindings.
fn pack_relief(
    root: &Path,
    name: &str,
    normals: bool,
    img: &mut image::RgbaImage,
) -> Result<(), String> {
    let read = |suffix: &str| {
        let path = root.join(format!("{name}_{suffix}.jpg"));
        let map = image::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if (map.width(), map.height()) != img.dimensions() {
            return Err(format!(
                "Unmatched material dimensions at {}",
                path.display()
            ));
        }
        Ok(map)
    };
    let arm = read("arm")?.into_rgb8();
    if normals {
        let height = read("disp")?.into_luma8();
        for ((pixel, ao), h) in img.pixels_mut().zip(arm.pixels()).zip(height.pixels()) {
            pixel[2] = ao[0];
            pixel[3] = h[0];
        }
    } else {
        for (albedo, roughness) in img.pixels_mut().zip(arm.pixels()) {
            albedo[3] = roughness[1];
        }
    }
    Ok(())
}

fn load_surfaces(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    root: &Path,
    normals: bool,
) -> Result<wgpu::TextureView, String> {
    let suffix = if normals { "nor_gl" } else { "diffuse" };
    let format = if normals {
        wgpu::TextureFormat::Rgba8Unorm
    } else {
        wgpu::TextureFormat::Rgba8UnormSrgb
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(suffix),
        size: wgpu::Extent3d {
            width: 1024,
            height: 1024,
            depth_or_array_layers: MATERIALS.len() as u32 + u32::from(normals),
        },
        mip_level_count: 11,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    // Layer 8 of the linear array holds RG slopes and two independent masks.
    // Keeping it out of the sRGB array avoids changing the response of the masks.
    for i in 0..texture.depth_or_array_layers() {
        let mut img = if let Some(name) = MATERIALS.get(i as usize) {
            let path = root.join(format!("{name}_{suffix}.jpg"));
            let mut img = image::open(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .into_rgba8();
            if img.dimensions() != (1024, 1024) {
                return Err(format!("Expected a 1K tile at {}", path.display()));
            }
            if i < 5 {
                pack_relief(root, name, normals, &mut img)?;
            }
            img
        } else {
            super::finish::relief()
        };
        for mip_level in 0..11 {
            let width = 1024 >> mip_level;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: i },
                    aspect: wgpu::TextureAspect::All,
                },
                img.as_raw(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width,
                    height: width,
                    depth_or_array_layers: 1,
                },
            );
            if width > 1 {
                img = image::imageops::thumbnail(&img, width / 2, width / 2);
            }
        }
    }
    Ok(texture.create_view(&Default::default()))
}

// A floating-point 2x2 box filter avoids the half-unit rounding offset
// used by thumbnail() for integer textures.
fn sky_mip(sky: &image::Rgb32FImage) -> image::Rgb32FImage {
    let (w, h) = sky.dimensions();
    image::Rgb32FImage::from_fn((w / 2).max(1), (h / 2).max(1), |x, y| {
        let at = |u: u32, v: u32| Vec3::from_array(sky.get_pixel(u.min(w - 1), v.min(h - 1)).0);
        let sum = at(x * 2, y * 2)
            + at(x * 2 + 1, y * 2)
            + at(x * 2, y * 2 + 1)
            + at(x * 2 + 1, y * 2 + 1);
        image::Rgb((sum * 0.25).to_array())
    })
}

type SkyIrradiance = [[f32; 4]; 9];

// Project the returning radiance onto the first three spherical harmonic
// bands. The cosine convolution divided by pi has gains 1, 2/3, 1/4.
// The coefficients below include normalization for the polynomial basis
// in surface.wgsl. Integrate over solid angle, not over panorama pixels.
fn irradiance(sample: impl Fn(Vec3) -> Vec3) -> SkyIrradiance {
    let mut moments = [Vec3::ZERO; 9];
    let mut weight = 0.;
    for j in 0..64 {
        let elevation = (0.5 - (j as f32 + 0.5) / 64.) * std::f32::consts::PI;
        let (y, radius) = elevation.sin_cos();
        for i in 0..128 {
            let angle = (i as f32 + 0.5) * std::f32::consts::TAU / 128.;
            let (s, c) = angle.sin_cos();
            let (x, z) = (radius * s, -radius * c);
            let color = sample(Vec3::new(x, y, z)) * radius;
            let basis = [
                1.,
                2. * x,
                2. * y,
                2. * z,
                3.75 * x * y,
                3.75 * y * z,
                3.75 * z * x,
                0.3125 * (3. * y * y - 1.),
                0.9375 * (x * x - z * z),
            ];
            for (moment, factor) in moments.iter_mut().zip(basis) {
                *moment += color * factor;
            }
            weight += radius;
        }
    }
    moments.map(|v| (v / weight).extend(0.).to_array())
}

// The panorama only contains sky. Approximate the lower hemisphere with
// indirect light from the warm stone and soil below the cloud deck.
fn sky_coefficients(sky: &image::Rgb32FImage, exposure: f32) -> SkyIrradiance {
    irradiance(|dir| {
        if dir.y < 0. {
            return Vec3::new(0.213, 0.175, 0.139);
        }
        let u = (dir.x.atan2(-dir.z) / std::f32::consts::TAU).rem_euclid(1.);
        let v = 0.5 - dir.y.asin() / std::f32::consts::PI;
        let x = (u * sky.width() as f32) as u32 % sky.width();
        let y = ((v * sky.height() as f32) as u32).min(sky.height() - 1);
        let cloud =
            (Vec3::from(sky.get_pixel(x, y).0) * exposure).clamp(Vec3::ZERO, Vec3::splat(16.));
        let value = cloud.dot(Vec3::new(0.2126, 0.7152, 0.0722));
        let f = ((value - 0.16) / 1.08).clamp(0., 1.);
        cloud.lerp(Vec3::splat(value), 0.39)
            * Vec3::new(0.76, 0.846, 0.965)
            * (0.69 + 0.52 * f * f * (3. - 2. * f))
    })
}

/// Normalize exposure against the upper hemisphere. Four stops of sky radiance
/// fit in the shared linear texture by storing the square root of intensity.
fn load_sky(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    root: &Path,
) -> Result<(wgpu::TextureView, SkyIrradiance), String> {
    let path = root.join("overcast_soil_puresky_2k.hdr");
    let mut sky = image::open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .into_rgb32f();
    let (width, height) = sky.dimensions();
    let top = (width * height / 2) as usize;
    let avg = sky.pixels().take(top).map(|p| p.0[1]).sum::<f32>() / top as f32;
    let exposure = 0.72 / avg.max(1e-6);
    let sky_sh = sky_coefficients(&sky, exposure);
    // Build the sky's roughness levels in linear radiance before encoding.
    // Otherwise the brightest reflected cloud edges flicker on rippled water.
    let levels = (width.max(height).ilog2() + 1).min(7);
    let mut rgba = Vec::with_capacity((width * height * 6) as usize);
    for mip in 0..levels {
        for pixel in sky.pixels() {
            rgba.extend_from_slice(
                &pixel
                    .0
                    .map(|x| ((x * exposure).sqrt() * 63.75).round() as u8),
            );
            rgba.push(255);
        }
        if mip + 1 < levels {
            sky = sky_mip(&sky);
        }
    }
    let view = device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("Cloud ceiling"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &rgba,
        )
        .create_view(&Default::default());
    Ok((view, sky_sh))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sky_projection_preserves_constant_light_and_direction() {
        let sky = irradiance(|d| Vec3::ONE + d * 0.5);
        assert!(Vec3::from_slice(&sky[0]).abs_diff_eq(Vec3::ONE, 0.001));
        for (i, axis) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
            assert!(Vec3::from_slice(&sky[i + 1]).abs_diff_eq(axis / 3., 0.001));
        }
        assert!(
            sky[4..]
                .iter()
                .all(|c| Vec3::from_slice(c).length() < 0.001)
        );
    }

    #[test]
    fn sky_mips_preserve_linear_energy_without_brightening_dark_channels() {
        let mut sky = image::Rgb32FImage::new(4, 2);
        sky.put_pixel(0, 0, image::Rgb([8., 2., 0.]));
        let result = sky_mip(&sky_mip(&sky));
        assert_eq!(result.get_pixel(0, 0).0, [1., 0.25, 0.]);
    }
    #[test]
    fn courtyard_glazing_has_paired_sashes_in_local_metres() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenes/colonial_courtyard.glb");
        let scene = orbital_rebellion_engine::SectorScene::load_glb(path).unwrap();
        let mut pairs = [0; 2];
        for mut mesh in scene.meshes {
            let name = mesh.material_name.as_deref().unwrap_or_default();
            if surface_kind(name) != 23 {
                continue;
            }
            sash_coordinates(name, &mut mesh.vertices, &mesh.indices);
            for tri in mesh.indices.as_chunks::<3>().0 {
                let uv = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize].uv);
                if uv.iter().all(|q| (q[0].abs() - 0.5575).abs() < 0.001) {
                    assert!(uv.iter().all(|q| q[1].abs() < 0.941));
                    let top = uv.iter().any(|q| q[1] > 0.93);
                    let bottom = uv.iter().any(|q| q[1] < -0.93);
                    assert_ne!(top, bottom);
                    pairs[usize::from(top)] += 1;
                }
            }
        }
        assert!(pairs[0] >= 24, "{pairs:?}");
        assert_eq!(pairs[0], pairs[1]);
    }

    #[test]
    fn lanterns_follow_their_walls_and_skip_freestanding_lights() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenes/colonial_courtyard.glb");
        let scene = orbital_rebellion_engine::SectorScene::load_glb(path).unwrap();
        let lamps = lanterns(&scene);
        assert!(lamps.len() <= 12);
        assert!(lamps.iter().any(|l| l.cover.is_some()));
        assert!(
            lamps
                .iter()
                .any(|l| l.cover.is_none() && (l.center.y - 2.86).abs() < 0.01)
        );
        assert!(!lamps.iter().any(|l| (l.center.y - 3.2).abs() < 0.13));
    }

    #[test]
    fn streetlamp_faces_collapse_to_distinct_pools() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenes");
        for name in ["colonial_courtyard", "concord_valley", "coastal_star_fort"] {
            let scene =
                orbital_rebellion_engine::SectorScene::load_glb(root.join(format!("{name}.glb")))
                    .unwrap();
            let lamps = streetlamps(&scene);
            assert!(lamps[0][3] > 0.);
            for (i, lamp) in lamps
                .iter()
                .enumerate()
                .take_while(|(_, lamp)| lamp[3] > 0.)
            {
                assert!((3.1..3.4).contains(&lamp[1]));
                for other in &lamps[..i] {
                    assert!((lamp[0] - other[0]).hypot(lamp[2] - other[2]) > 0.9);
                }
            }
        }
    }

    #[test]
    fn shadow_projection_centers_near_camera_and_orders_blockers_first() {
        let center = Vec3::new(-60.0, 1.7, -19.2);
        let sun = Vec3::from_array(super::super::SUN_DIR).normalize();
        let vp = light_matrix(center, sun, 32.0, NEAR_SIZE);
        let p = vp.transform_point3(center);
        assert!(p.x.abs() < 0.001 && p.y.abs() < 0.001);
        assert!((0.0..1.0).contains(&p.z));
        assert!(vp.transform_point3(center + sun).z < p.z);
    }
}
