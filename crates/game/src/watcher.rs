use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const POLL_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct ChangedAssets {
    pub sky_shader: bool,
    pub toon_shader: bool,
    pub cockpit_shader: bool,
    pub pilot_tuning: bool,
    pub frame_tuning: bool,
    pub weapons_tuning: bool,
    pub knox_barks: bool,
    pub courtyard_scene: bool,
}

impl ChangedAssets {
    pub fn any(&self) -> bool {
        self.sky_shader
            || self.toon_shader
            || self.cockpit_shader
            || self.pilot_tuning
            || self.frame_tuning
            || self.weapons_tuning
            || self.knox_barks
            || self.courtyard_scene
    }
}

pub struct AssetWatcher {
    sky_path: PathBuf,
    toon_path: PathBuf,
    cockpit_path: PathBuf,
    tuning_path: PathBuf,
    frame_tuning_path: PathBuf,
    weapons_path: PathBuf,
    knox_barks_path: PathBuf,
    scene_path: PathBuf,
    sky_mtime: Option<SystemTime>,
    toon_mtime: Option<SystemTime>,
    cockpit_mtime: Option<SystemTime>,
    tuning_mtime: Option<SystemTime>,
    frame_tuning_mtime: Option<SystemTime>,
    weapons_mtime: Option<SystemTime>,
    knox_barks_mtime: Option<SystemTime>,
    scene_mtime: Option<SystemTime>,
    last_poll: Instant,
}

impl AssetWatcher {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        sky_path: PathBuf,
        toon_path: PathBuf,
        cockpit_path: PathBuf,
        tuning_path: PathBuf,
        frame_tuning_path: PathBuf,
        weapons_path: PathBuf,
        knox_barks_path: PathBuf,
        scene_path: PathBuf,
    ) -> Self {
        Self {
            sky_mtime: file_mtime(&sky_path),
            toon_mtime: file_mtime(&toon_path),
            cockpit_mtime: file_mtime(&cockpit_path),
            tuning_mtime: file_mtime(&tuning_path),
            frame_tuning_mtime: file_mtime(&frame_tuning_path),
            weapons_mtime: file_mtime(&weapons_path),
            knox_barks_mtime: file_mtime(&knox_barks_path),
            scene_mtime: file_mtime(&scene_path),
            sky_path,
            toon_path,
            cockpit_path,
            tuning_path,
            frame_tuning_path,
            weapons_path,
            knox_barks_path,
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

        changed.sky_shader = is_modified(&self.sky_path, self.sky_mtime);
        changed.toon_shader = is_modified(&self.toon_path, self.toon_mtime);
        changed.cockpit_shader = is_modified(&self.cockpit_path, self.cockpit_mtime);
        changed.pilot_tuning = is_modified(&self.tuning_path, self.tuning_mtime);
        changed.frame_tuning = is_modified(&self.frame_tuning_path, self.frame_tuning_mtime);
        changed.weapons_tuning = is_modified(&self.weapons_path, self.weapons_mtime);
        changed.knox_barks = is_modified(&self.knox_barks_path, self.knox_barks_mtime);
        changed.courtyard_scene = is_modified(&self.scene_path, self.scene_mtime);
        changed
    }

    /// Commits the current file timestamp after a successful reload so failed mid-write reads retry.
    pub fn mark_reloaded(&mut self, done: &ChangedAssets) {
        if done.sky_shader {
            self.sky_mtime = file_mtime(&self.sky_path);
        }
        if done.toon_shader {
            self.toon_mtime = file_mtime(&self.toon_path);
        }
        if done.cockpit_shader {
            self.cockpit_mtime = file_mtime(&self.cockpit_path);
        }
        if done.pilot_tuning {
            self.tuning_mtime = file_mtime(&self.tuning_path);
        }
        if done.frame_tuning {
            self.frame_tuning_mtime = file_mtime(&self.frame_tuning_path);
        }
        if done.weapons_tuning {
            self.weapons_mtime = file_mtime(&self.weapons_path);
        }
        if done.knox_barks {
            self.knox_barks_mtime = file_mtime(&self.knox_barks_path);
        }
        if done.courtyard_scene {
            self.scene_mtime = file_mtime(&self.scene_path);
        }
    }
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

fn is_modified(path: &Path, prev: Option<SystemTime>) -> bool {
    let next = file_mtime(path);
    next.is_some() && next != prev
}
