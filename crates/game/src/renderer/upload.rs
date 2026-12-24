//! Assemble the world draw directly in the queue's two mapped staging buffers.
//! Equipment vertices follow the main batch. Only their indices move into the
//! middle of the draw, preserving the first-person prefix and world draw order.
use super::{DynamicMeshBuffer, SceneVertex};
use crate::frame_visuals::EquipmentBatch;
use rayon::{Scope, ThreadPool};
use std::mem::{size_of, size_of_val};
use wgpu::WriteOnly;

#[cfg(test)]
mod tests;

type Bytes<'a> = WriteOnly<'a, [u8]>;
const BLOCK: usize = 128 * 1024;

pub(super) struct Outline<'a> {
    pub vertices: &'a [SceneVertex],
    pub indices: &'a [u32],
    pub equipment: &'a [EquipmentBatch],
    pub insert_at: usize,
}

impl DynamicMeshBuffer {
    pub(super) fn upload_outlined(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mesh: Outline<'_>,
        pool: Option<&ThreadPool>,
    ) {
        let (vertices, indices) = mesh.counts();
        if !self.prepare(device, vertices, indices) {
            return;
        }
        let map = |buffer: &wgpu::Buffer, bytes: usize| {
            let size = wgpu::BufferSize::new(bytes as u64).expect("nonempty mesh");
            queue
                .write_buffer_with(buffer, 0, size)
                .expect("dynamic mesh staging")
        };
        let mut vb = map(&self.vb, vertices * size_of::<SceneVertex>());
        let mut ib = map(&self.ib, indices * size_of::<u32>());
        mesh.stage(vb.slice(..), ib.slice(..), pool);
        // Both views drop here, after every scoped job has completed.
    }
}

impl Outline<'_> {
    fn counts(&self) -> (usize, usize) {
        self.equipment.iter().fold(
            (self.vertices.len(), self.indices.len()),
            |(v, i), batch| (v + batch.vertices.len(), i + batch.indices.len()),
        )
    }

    fn stage<'a>(
        &'a self,
        mut vertices: Bytes<'a>,
        mut indices: Bytes<'a>,
        pool: Option<&ThreadPool>,
    ) {
        let threaded = pool.filter(|_| vertices.len() >= BLOCK || indices.len() >= BLOCK);
        let (prefix, suffix) = self.indices.split_at(self.insert_at);
        let mut fill = |scope: Option<&Scope<'a>>| {
            append(&mut vertices, self.vertices, scope, copy);
            append(&mut indices, prefix, scope, copy);
            let mut base = self.vertices.len() as u32;
            for batch in self.equipment {
                append(&mut vertices, &batch.vertices, scope, copy);
                let offset = base;
                append(&mut indices, &batch.indices, scope, move |dest, src| {
                    let (words, _) = dest.into_chunks::<4>();
                    words.write_iter(src.iter().map(|i| (i + offset).to_ne_bytes()));
                });
                base += batch.vertices.len() as u32;
            }
            append(&mut indices, suffix, scope, copy);
            debug_assert!(vertices.is_empty() && indices.is_empty());
        };
        if let Some(pool) = threaded {
            pool.in_place_scope(|scope| fill(Some(scope)));
        } else {
            fill(None);
        }
    }
}

fn copy<T: bytemuck::Pod>(mut dest: Bytes<'_>, src: &[T]) {
    dest.copy_from_slice(bytemuck::cast_slice(src));
}

// wgpu 30 allows sending fixed-size WriteOnly arrays to another thread.
// Split the view on the caller and let workers write just their own blocks.
// Short runs and final partial blocks stay on the caller.
fn append<'a, T: Sync>(
    remaining: &mut Bytes<'a>,
    src: &'a [T],
    scope: Option<&Scope<'a>>,
    write: impl Fn(Bytes<'_>, &[T]) + Send + Copy + 'a,
) {
    let dest = remaining
        .split_off(..size_of_val(src))
        .expect("mesh staging size");
    if let Some(scope) = scope
        && dest.len() >= BLOCK
    {
        const {
            assert!(BLOCK.is_multiple_of(size_of::<T>()));
        }
        let (blocks, tail) = dest.into_chunks::<BLOCK>();
        let mut chunks = src.chunks_exact(BLOCK / size_of::<T>());
        for (block, input) in blocks.into_iter().zip(&mut chunks) {
            scope.spawn(move |_| write(block.into(), input));
        }
        write(tail, chunks.remainder());
    } else {
        write(dest, src);
    }
}
