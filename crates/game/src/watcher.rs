use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const POLL_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct ChangedAssets {
    pub sky_shader: bool,
    pub surface_shader: bool,
    pub cockpit_shader: bool,
    pub pilot_tuning: bool,
    pub frame_tuning: bool,
    pub frame_variants: bool,
    pub weapons_tuning: bool,
    pub knox_barks: bool,
    pub courtyard_scene: bool,
}

impl ChangedAssets {
    pub fn any(&self) -> bool {
        self.sky_shader
            || self.surface_shader
            || self.cockpit_shader
            || self.pilot_tuning
            || self.frame_tuning
            || self.frame_variants
            || self.weapons_tuning
            || self.knox_barks
            || self.courtyard_scene
    }
}

pub struct WatchedPaths {
    pub sky_shader: PathBuf,
    pub surface_shader: PathBuf,
    pub cockpit_shader: PathBuf,
    pub pilot_tuning: PathBuf,
    pub frame_tuning: PathBuf,
    pub frame_variants: PathBuf,
    pub weapons_tuning: PathBuf,
    pub knox_barks: PathBuf,
    pub courtyard_scene: PathBuf,
}

pub struct AssetWatcher {
    paths: WatchedPaths,
    sky_mtime: Option<SystemTime>,
    surface_mtime: Option<SystemTime>,
    cockpit_mtime: Option<SystemTime>,
    tuning_mtime: Option<SystemTime>,
    frame_tuning_mtime: Option<SystemTime>,
    frame_variants_mtime: Option<SystemTime>,
    weapons_mtime: Option<SystemTime>,
    knox_barks_mtime: Option<SystemTime>,
    scene_mtime: Option<SystemTime>,
    last_poll: Instant,
}

impl AssetWatcher {
    pub fn new(paths: WatchedPaths) -> Self {
        Self {
            sky_mtime: file_mtime(&paths.sky_shader),
            surface_mtime: file_mtime(&paths.surface_shader),
            cockpit_mtime: file_mtime(&paths.cockpit_shader),
            tuning_mtime: file_mtime(&paths.pilot_tuning),
            frame_tuning_mtime: file_mtime(&paths.frame_tuning),
            frame_variants_mtime: file_mtime(&paths.frame_variants),
            weapons_mtime: file_mtime(&paths.weapons_tuning),
            knox_barks_mtime: file_mtime(&paths.knox_barks),
            scene_mtime: file_mtime(&paths.courtyard_scene),
            paths,
            last_poll: Instant::now(),
        }
    }

    pub fn poll(&mut self) -> ChangedAssets {
        let mut changed = ChangedAssets::default();
        if self.last_poll.elapsed() < POLL_INTERVAL {
            return changed;
        }
        self.last_poll = Instant::now();

        changed.sky_shader = is_modified(&self.paths.sky_shader, self.sky_mtime);
        changed.surface_shader = is_modified(&self.paths.surface_shader, self.surface_mtime);
        changed.cockpit_shader = is_modified(&self.paths.cockpit_shader, self.cockpit_mtime);
        changed.pilot_tuning = is_modified(&self.paths.pilot_tuning, self.tuning_mtime);
        changed.frame_tuning = is_modified(&self.paths.frame_tuning, self.frame_tuning_mtime);
        changed.frame_variants = is_modified(&self.paths.frame_variants, self.frame_variants_mtime);
        changed.weapons_tuning = is_modified(&self.paths.weapons_tuning, self.weapons_mtime);
        changed.knox_barks = is_modified(&self.paths.knox_barks, self.knox_barks_mtime);
        changed.courtyard_scene = is_modified(&self.paths.courtyard_scene, self.scene_mtime);
        changed
    }

    /// Commits the current file timestamp after a successful reload so failed mid-write reads retry.
    pub fn mark_reloaded(&mut self, done: &ChangedAssets) {
        if done.sky_shader {
            self.sky_mtime = file_mtime(&self.paths.sky_shader);
        }
        if done.surface_shader {
            self.surface_mtime = file_mtime(&self.paths.surface_shader);
        }
        if done.cockpit_shader {
            self.cockpit_mtime = file_mtime(&self.paths.cockpit_shader);
        }
        if done.pilot_tuning {
            self.tuning_mtime = file_mtime(&self.paths.pilot_tuning);
        }
        if done.frame_tuning {
            self.frame_tuning_mtime = file_mtime(&self.paths.frame_tuning);
        }
        if done.frame_variants {
            self.frame_variants_mtime = file_mtime(&self.paths.frame_variants);
        }
        if done.weapons_tuning {
            self.weapons_mtime = file_mtime(&self.paths.weapons_tuning);
        }
        if done.knox_barks {
            self.knox_barks_mtime = file_mtime(&self.paths.knox_barks);
        }
        if done.courtyard_scene {
            self.scene_mtime = file_mtime(&self.paths.courtyard_scene);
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
