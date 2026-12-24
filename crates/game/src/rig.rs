//! Decoder shared by the 1.8 m and 7 m Mixamo exports.
use glam::{Mat4, Vec3, vec3};
use std::path::Path;

pub struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub uv: [f32; 2],
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

pub struct Skin {
    pub bind: [Vec3; 28],
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

pub fn decode(path: &Path) -> Result<(Skin, image::RgbaImage), String> {
    let (doc, buffers, images) = gltf::import(path).map_err(|e| e.to_string())?;
    let bytes = |b: gltf::Buffer<'_>| Some(&buffers[b.index()].0[..]);
    let skin = doc.skins().next().ok_or("missing skeleton")?;
    // Fixed slots refer to the shipped rig, never guess on re-export.
    let names = skin
        .joints()
        .map(|j| j.name().unwrap_or("").rsplit(':').next().unwrap())
        .collect::<Vec<_>>();
    for (i, name) in [
        (5, "Head"),
        (9, "LeftArm"),
        (14, "RightArm"),
        (18, "LeftUpLeg"),
        (23, "RightUpLeg"),
    ] {
        if names.get(i) != Some(&name) {
            return Err(format!("expected {name} at slot {i}"));
        }
    }
    let flip = vec3(-1., 1., -1.);
    let bind = skin
        .reader(bytes)
        .read_inverse_bind_matrices()
        .ok_or("missing bind pose")?
        .map(|m| flip * Mat4::from_cols_array_2d(&m).inverse().w_axis.truncate())
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "expected 28 joints")?;
    let mesh = doc
        .meshes()
        .next()
        .and_then(|m| m.primitives().next())
        .ok_or("missing geometry")?;
    let r = mesh.reader(bytes);
    let vertices: Vec<_> = r
        .read_positions()
        .ok_or("missing positions")?
        .zip(r.read_normals().ok_or("missing normals")?)
        .zip(r.read_tex_coords(0).ok_or("missing UVs")?.into_f32())
        .zip(r.read_joints(0).ok_or("missing joints")?.into_u16())
        .zip(r.read_weights(0).ok_or("missing weights")?.into_f32())
        .map(|((((p, n), uv), joints), weights)| Vertex {
            position: flip * Vec3::from(p),
            normal: flip * Vec3::from(n),
            uv,
            joints,
            weights,
        })
        .collect();
    let indices: Vec<_> = r
        .read_indices()
        .ok_or("missing indices")?
        .into_u32()
        .collect();
    if indices.iter().any(|&i| i as usize >= vertices.len())
        || vertices.iter().any(|v| v.joints.iter().any(|&j| j >= 28))
    {
        return Err("invalid skin indices".into());
    }
    let im = images.into_iter().next().ok_or("missing base color")?;
    let atlas = match im.format {
        gltf::image::Format::R8G8B8 => image::RgbImage::from_raw(im.width, im.height, im.pixels)
            .map(|im| image::DynamicImage::ImageRgb8(im).into_rgba8()),
        gltf::image::Format::R8G8B8A8 => image::RgbaImage::from_raw(im.width, im.height, im.pixels),
        _ => None,
    }
    .ok_or("expected RGB or RGBA skin atlas")?;
    Ok((
        Skin {
            bind,
            vertices,
            indices,
        },
        atlas,
    ))
}
