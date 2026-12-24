//! Opt-in final frame readback for visual regression checks. No readback on ordinary runs.
use std::{io::BufWriter, path::Path};

fn pitch(width: u32) -> u32 {
    (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

pub(super) fn capture_frame(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    texture: &wgpu::Texture,
) -> wgpu::Buffer {
    let stride = pitch(texture.width());
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Smoke test screenshot"),
        size: u64::from(stride) * u64::from(texture.height()),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    buffer
}

pub(super) fn write_capture(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    buffer: wgpu::Buffer,
    path: Option<&Path>,
    movie: Option<&mut std::fs::File>,
) -> Result<(), Box<dyn std::error::Error>> {
    use wgpu::TextureFormat::*;
    let bgra = match config.format {
        Bgra8UnormSrgb | Bgra8Unorm => true,
        Rgba8UnormSrgb | Rgba8Unorm => false,
        _ => return Err("unsupported capture format".into()),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::PollType::wait_indefinitely())?;
    rx.recv()??;
    let mapped = buffer.slice(..).get_mapped_range()?;
    if let Some(file) = movie {
        use std::io::Write;
        let line = 4 * config.width as usize;
        if bgra && pitch(config.width) as usize == line {
            file.write_all(&mapped)?;
        } else {
            for row in mapped.chunks_exact(pitch(config.width) as usize) {
                if bgra {
                    file.write_all(&row[..line])?;
                } else {
                    let mut bytes = row[..line].to_vec();
                    for p in bytes.as_chunks_mut::<4>().0 {
                        p.swap(0, 2);
                    }
                    file.write_all(&bytes)?;
                }
            }
        }
    }
    let Some(path) = path else {
        return Ok(());
    };
    let mut rgb = Vec::with_capacity((config.width * config.height * 3) as usize);
    for row in mapped.chunks_exact(pitch(config.width) as usize) {
        for p in row[..4 * config.width as usize].as_chunks::<4>().0 {
            rgb.extend_from_slice(&[
                p[if bgra { 2 } else { 0 }],
                p[1],
                p[if bgra { 0 } else { 2 }],
            ]);
        }
    }
    let mut encoder = png::Encoder::new(
        BufWriter::new(std::fs::File::create(path)?),
        config.width,
        config.height,
    );
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgb)?;
    writer.finish()?;
    Ok(())
}
