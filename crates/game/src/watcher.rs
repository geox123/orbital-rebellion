use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const POLL_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct ChangedAssets {
    pub sky_shader: bool,
    pub toon_shader: bool,
    pub pilot_tuning: bool,
    pub courtyard_scene: bool,
}

impl ChangedAssets {
    pub fn any(&self) -> bool {
        self.sky_shader || self.toon_shader || self.pilot_tuning || self.courtyard_scene
    }
}

pub struct AssetWatcher {
    sky_path: PathBuf,
    toon_path: PathBuf,
    tuning_path: PathBuf,
    scene_path: PathBuf,
    sky_mtime: Option<SystemTime>,
    toon_mtime: Option<SystemTime>,
    tuning_mtime: Option<SystemTime>,
    scene_mtime: Option<SystemTime>,
    last_poll: Instant,
}

impl AssetWatcher {
    pub fn new(sky_path: PathBuf, toon_path: PathBuf, tuning_path: PathBuf, scene_path: PathBuf) -> Self {
        Self {
            sky_mtime: file_mtime(&sky_path),
            toon_mtime: file_mtime(&toon_path),
            tuning_mtime: file_mtime(&tuning_path),
            scene_mtime: file_mtime(&scene_path),
            sky_path,
            toon_path,
            tuning_path,
            scene_path,
            last_poll: Instant::now(),
        }
    }

    pub fn poll(&mut self) -> ChangedAssets {
        let mut changed = ChangedAssets::default();
        if self.last_poll.elapsed() < POLL_INTERVAL {
            return changed;
        }
        self.last_poll = Instant::now();

        changed.sky_shader = update_mtime(&self.sky_path, &mut self.sky_mtime);
        changed.toon_shader = update_mtime(&self.toon_path, &mut self.toon_mtime);
        changed.pilot_tuning = update_mtime(&self.tuning_path, &mut self.tuning_mtime);
        changed.courtyard_scene = update_mtime(&self.scene_path, &mut self.scene_mtime);
        changed
    }
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

fn update_mtime(path: &Path, prev: &mut Option<SystemTime>) -> bool {
    let next = file_mtime(path);
    if next.is_some() && next != *prev {
        *prev = next;
        true
    } else {
        false
    }
}
