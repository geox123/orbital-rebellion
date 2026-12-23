use std::collections::HashMap;
use std::fs;
use std::path::Path;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::EngineError;
use crate::frame::{FrameModelKind, LanternCoreId};

/// Tactical posture orders issued to autonomous Knox (`[Q]` cycles, `[1]`–`[5]` direct).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum KnoxPosture {
    #[default]
    Follow,
    Guard,
    Suppress,
    Hold,
    Embark,
}

impl KnoxPosture {
    pub const ALL: [Self; 5] = [
        Self::Follow,
        Self::Guard,
        Self::Suppress,
        Self::Hold,
        Self::Embark,
    ];

    pub fn cycle_next(self) -> Self {
        match self {
            Self::Follow => Self::Guard,
            Self::Guard => Self::Suppress,
            Self::Suppress => Self::Hold,
            Self::Hold => Self::Embark,
            Self::Embark => Self::Follow,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Follow => "FOLLOW",
            Self::Guard => "GUARD",
            Self::Suppress => "SUPPRESS",
            Self::Hold => "HOLD",
            Self::Embark => "EMBARK",
        }
    }
}

/// Ownership state of Knox's portable Lantern Core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnoxCoreState {
    CarriedByPilot {
        core: LanternCoreId,
    },
    PilotedByPlayer {
        core: LanternCoreId,
        frame_id: u32,
    },
    AutonomousFrame {
        core: LanternCoreId,
        frame_id: u32,
        posture: KnoxPosture,
    },
}

/// Logical trigger for a contextual Knox radio transmission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KnoxBarkTrigger {
    PostureOrder(KnoxPosture),
    PilotFlank,
    HeavyDamage,
    WeaponSwap,
    ChassisTransfer(FrameModelKind),
    ChassisDestroyedRecall,
}

impl KnoxBarkTrigger {
    fn key(self) -> KnoxBarkKey {
        match self {
            Self::PostureOrder(KnoxPosture::Follow) => KnoxBarkKey::Follow,
            Self::PostureOrder(KnoxPosture::Guard) => KnoxBarkKey::Guard,
            Self::PostureOrder(KnoxPosture::Suppress) => KnoxBarkKey::Suppress,
            Self::PostureOrder(KnoxPosture::Hold) => KnoxBarkKey::Hold,
            Self::PostureOrder(KnoxPosture::Embark) => KnoxBarkKey::Embark,
            Self::PilotFlank => KnoxBarkKey::PilotFlank,
            Self::HeavyDamage => KnoxBarkKey::HeavyDamage,
            Self::WeaponSwap => KnoxBarkKey::WeaponSwap,
            Self::ChassisTransfer(FrameModelKind::Minuteman) => {
                KnoxBarkKey::ChassisTransferMinuteman
            }
            Self::ChassisTransfer(FrameModelKind::RoyalDragoon) => {
                KnoxBarkKey::ChassisTransferRoyalDragoon
            }
            Self::ChassisDestroyedRecall => KnoxBarkKey::ChassisDestroyedRecall,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KnoxBarkKey {
    Follow,
    Guard,
    Suppress,
    Hold,
    Embark,
    PilotFlank,
    HeavyDamage,
    WeaponSwap,
    ChassisTransferMinuteman,
    ChassisTransferRoyalDragoon,
    ChassisDestroyedRecall,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KnoxBarkEntry {
    pub trigger: KnoxBarkKey,
    pub lines: Vec<String>,
    pub pitch_hz: f32,
    pub duration_sec: f32,
    pub cooldown_sec: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KnoxBarkCatalog {
    pub callsign: String,
    pub entries: Vec<KnoxBarkEntry>,
}

impl Default for KnoxBarkCatalog {
    fn default() -> Self {
        Self::embedded_default()
    }
}

impl KnoxBarkCatalog {
    pub fn embedded_default() -> Self {
        Self::from_ron_str(include_str!("../../../assets/tuning/knox_barks.ron"))
            .expect("embedded assets/tuning/knox_barks.ron must be valid")
    }

    pub fn load_ron(path: impl AsRef<Path>) -> Result<Self, EngineError> {
        let path = path.as_ref();
        let text = fs::read_to_string(path).map_err(|source| EngineError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::from_ron_str(&text)
    }

    pub fn from_ron_str(text: &str) -> Result<Self, EngineError> {
        let catalog: Self =
            ron::from_str(text).map_err(|source| EngineError::Ron(source.to_string()))?;
        if catalog.entries.is_empty() {
            return Err(EngineError::Ron(
                "knox_barks catalog must contain at least one entry".to_string(),
            ));
        }
        Ok(catalog)
    }

    pub fn entry(&self, trigger: KnoxBarkTrigger) -> Option<&KnoxBarkEntry> {
        let key = trigger.key();
        self.entries.iter().find(|e| e.trigger == key)
    }
}

/// Emitted radio bark event consumed by the game's audio bus and HUD comms portrait.
#[derive(Clone, Debug, PartialEq)]
pub struct KnoxBarkEvent {
    pub trigger: KnoxBarkTrigger,
    pub callsign: String,
    pub subtitle: String,
    pub pitch_hz: f32,
    pub duration_sec: f32,
}

/// Discrete Knox state transitions emitted by the simulation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnoxEvent {
    PostureChanged {
        posture: KnoxPosture,
    },
    CoreAutoRecalled {
        core: LanternCoreId,
        destroyed_frame_id: u32,
    },
}

/// Read-only status snapshot of Knox AI partner.
#[derive(Clone, Copy, Debug)]
pub struct KnoxSnapshot {
    pub state: KnoxCoreState,
    pub posture: KnoxPosture,
    pub active_waypoints_remaining: usize,
    pub target_pos: Option<Vec3>,
    pub guard_anchor: Option<Vec3>,
    pub embark_ready: bool,
}

/// Internal runtime state for Knox's HSM, path cache, and bark cooldowns.
pub(crate) struct KnoxBrain {
    pub state: KnoxCoreState,
    pub posture: KnoxPosture,
    pub guard_anchor: Option<Vec3>,
    pub target_pos: Option<Vec3>,
    pub path: Vec<Vec3>,
    pub path_timer: f32,
    pub embark_ready: bool,
    pub heavy_damage_barked: bool,
    pub flank_bark_cooldown: f32,
    bark_cooldowns: HashMap<KnoxBarkKey, f32>,
    bark_cursor: HashMap<KnoxBarkKey, usize>,
}

impl KnoxBrain {
    pub fn new(initial_core: Option<LanternCoreId>) -> Self {
        Self {
            state: KnoxCoreState::CarriedByPilot {
                core: initial_core.unwrap_or(LanternCoreId(1)),
            },
            posture: KnoxPosture::Follow,
            guard_anchor: None,
            target_pos: None,
            path: Vec::new(),
            path_timer: 0.0,
            embark_ready: false,
            heavy_damage_barked: false,
            flank_bark_cooldown: 0.0,
            bark_cooldowns: HashMap::new(),
            bark_cursor: HashMap::new(),
        }
    }

    pub fn tick_timers(&mut self, dt: f32) {
        self.path_timer = (self.path_timer - dt).max(0.0);
        self.flank_bark_cooldown = (self.flank_bark_cooldown - dt).max(0.0);
        for cd in self.bark_cooldowns.values_mut() {
            *cd = (*cd - dt).max(0.0);
        }
    }

    pub fn try_emit_bark(
        &mut self,
        catalog: &KnoxBarkCatalog,
        trigger: KnoxBarkTrigger,
    ) -> Option<KnoxBarkEvent> {
        let key = trigger.key();
        if self.bark_cooldowns.get(&key).copied().unwrap_or(0.0) > 0.0 {
            return None;
        }
        let entry = catalog.entry(trigger)?;
        if entry.lines.is_empty() {
            return None;
        }
        let idx = self.bark_cursor.entry(key).or_insert(0);
        let line = entry.lines[*idx % entry.lines.len()].clone();
        *idx = (*idx + 1) % entry.lines.len();
        self.bark_cooldowns.insert(key, entry.cooldown_sec.max(0.0));
        Some(KnoxBarkEvent {
            trigger,
            callsign: catalog.callsign.clone(),
            subtitle: line,
            pitch_hz: entry.pitch_hz,
            duration_sec: entry.duration_sec,
        })
    }

    pub fn snapshot(&self) -> KnoxSnapshot {
        KnoxSnapshot {
            state: self.state,
            posture: self.posture,
            active_waypoints_remaining: self.path.len(),
            target_pos: self.target_pos,
            guard_anchor: self.guard_anchor,
            embark_ready: self.embark_ready,
        }
    }
}
