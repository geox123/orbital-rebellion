//! Optional benchmark detail. Keep the measured loop free of file I/O and formatting.
use super::{DynamicMeshes, FrameCombatSnapshot, FrameTiming};
use glam::Vec3;
use orbital_rebellion_engine::InfantryBotSnapshot;
use std::{
    env,
    fs::File,
    io::{self, BufWriter, Write},
    path::PathBuf,
    time::Duration,
};

pub(super) struct Trace {
    path: PathBuf,
    rows: Vec<Row>,
}

#[derive(Default)]
pub(super) struct Actors {
    prepare: Duration,
    eye: Vec3,
    frames: usize,
    infantry: usize,
    near: usize,
    vertices: usize,
    indices: usize,
}

impl Actors {
    pub(super) fn sample(
        prepare: Duration,
        eye: Vec3,
        frames: &[FrameCombatSnapshot],
        infantry: &[InfantryBotSnapshot],
        meshes: &DynamicMeshes,
    ) -> Self {
        let alive = infantry.iter().filter(|s| s.alive);
        Self {
            prepare,
            eye,
            frames: frames.iter().filter(|f| !f.downed).count(),
            infantry: alive.clone().count(),
            near: alive
                .filter(|s| s.position.distance_squared(eye) < 11. * 11.)
                .count(),
            vertices: meshes.outlined_verts.len(),
            indices: meshes.outlined_indices.len(),
        }
    }
}

struct Row {
    actors: Actors,
    spans: [Duration; 5],
    bytes: usize,
    vertices: usize,
    indices: usize,
    vertex_capacity: usize,
    index_capacity: usize,
}

impl Trace {
    pub(super) fn from_env(samples: u64) -> Result<Option<Self>, String> {
        let Some(path) = env::var_os("ORBITAL_FRAME_TRACE").map(PathBuf::from) else {
            return Ok(None);
        };
        if path.as_os_str().is_empty() || path.exists() {
            return Err(format!(
                "ORBITAL_FRAME_TRACE requires a new file path ({})",
                path.display()
            ));
        }
        let mut rows = Vec::new();
        rows.try_reserve_exact(usize::try_from(samples).map_err(|_| "Frame trace too large")?)
            .map_err(|err| format!("Cannot reserve frame trace for {samples} samples ({err})"))?;
        Ok(Some(Self { path, rows }))
    }

    pub(super) fn record(
        &mut self,
        actors: Actors,
        spans: [Duration; 5],
        bytes: usize,
        meshes: &DynamicMeshes,
    ) {
        self.rows.push(Row {
            actors,
            spans,
            bytes,
            vertices: meshes.outlined_verts.len(),
            indices: meshes.outlined_indices.len(),
            vertex_capacity: meshes.outlined_verts.capacity(),
            index_capacity: meshes.outlined_indices.capacity(),
        });
    }

    pub(super) fn save(self, intervals: &[Duration]) -> Result<(), String> {
        if self.rows.len() != intervals.len() {
            return Err("Frame trace and presentation counts differ".into());
        }
        File::create_new(&self.path)
            .and_then(|file| self.write_csv(BufWriter::new(file), intervals))
            .map_err(|err| format!("Cannot write frame trace {} ({err})", self.path.display()))
    }

    fn write_csv(&self, mut file: impl Write, intervals: &[Duration]) -> io::Result<()> {
        // prepare is part of actors. Only outlined_bytes includes the separate equipment batches.
        writeln!(
            file,
            "frame,interval_us,update_us,pose_us,actors_us,prepare_us,detail_us,upload_us,remaining_us,eye_x,eye_y,eye_z,frames_alive,infantry_alive,infantry_near,prepare_vertices,prepare_indices,world_vertices,world_indices,vertex_capacity,index_capacity,outlined_bytes"
        )?;
        for (i, (row, interval)) in self.rows.iter().zip(intervals).enumerate() {
            let frame = FrameTiming::WARMUP + i as u64;
            let remaining = interval.saturating_sub(row.spans.iter().sum());
            let [update, pose, actors, detail, upload] = row.spans.map(|span| span.as_micros());
            let a = &row.actors;
            writeln!(
                file,
                "{frame},{},{update},{pose},{actors},{},{detail},{upload},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                interval.as_micros(),
                a.prepare.as_micros(),
                remaining.as_micros(),
                a.eye.x,
                a.eye.y,
                a.eye.z,
                a.frames,
                a.infantry,
                a.near,
                a.vertices,
                a.indices,
                row.vertices,
                row.indices,
                row.vertex_capacity,
                row.index_capacity,
                row.bytes
            )?;
        }
        file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn frame_trace_keeps_present_order_and_counts_prepare_once() {
        let mut trace = Trace {
            path: PathBuf::new(),
            rows: Vec::new(),
        };
        let mut timing = FrameTiming::default();
        let mut now = Instant::now();
        timing.presented(FrameTiming::WARMUP, now);
        for us in [900, 700] {
            now += Duration::from_micros(us);
            timing.presented(FrameTiming::WARMUP + timing.intervals.len() as u64 + 1, now);
            trace.record(
                Actors {
                    prepare: Duration::from_micros(60),
                    ..Default::default()
                },
                [Duration::from_micros(100); 5],
                123,
                &DynamicMeshes::default(),
            );
        }
        let mut csv = Vec::new();
        trace.write_csv(&mut csv, &timing.intervals).unwrap();
        let csv = String::from_utf8(csv).unwrap();
        let rows: Vec<_> = csv.lines().collect();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|row| row.split(',').count() == 22));
        assert!(rows[0].starts_with("frame,interval_us,update_us,pose_us,actors_us,prepare_us,"));
        assert!(rows[0].ends_with("index_capacity,outlined_bytes"));
        assert!(rows[1].starts_with("32,900,100,100,100,60,100,100,400,"));
        assert!(rows[2].starts_with("33,700,100,100,100,60,100,100,200,"));
        assert!(rows[2].ends_with(",123"));
    }

    #[test]
    fn frame_trace_never_overwrites_a_file_created_during_playback() {
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!("orbital-trace-{id}.csv"));
        let trace = || Trace {
            path: path.clone(),
            rows: Vec::new(),
        };
        assert!(trace().save(&[Duration::ZERO]).is_err());
        assert!(!path.exists());
        File::create_new(&path).unwrap().write_all(b"keep").unwrap();
        assert!(trace().save(&[]).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"keep");
        std::fs::remove_file(path).unwrap();
    }
}
