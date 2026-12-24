use std::collections::HashMap;
use std::fs;
use std::path::Path;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::EngineError;
use crate::frame::{FrameModelKind, LanternCoreId};
use crate::nav::DualScaleNavMaps;

pub(crate) const KNOX_FLANK_MIN_Y: f32 = 2.8;
pub(crate) const KNOX_FOLLOW_STANDOFF: f32 = 5.5;
pub(crate) const KNOX_GUARD_STANDOFF: f32 = 2.0;
pub(crate) const KNOX_SUPPRESS_STANDOFF: f32 = 2.5;
pub(crate) const KNOX_SUPPRESS_GOAL_DIST: f32 = 11.0;
pub(crate) const KNOX_REPATH_INTERVAL_SEC: f32 = 0.35;
pub(crate) const KNOX_WAYPOINT_TOLERANCE: f32 = 1.1;
pub(crate) const KNOX_SHIELD_DAMAGE_RATIO: f32 = 0.15;
pub(crate) const KNOX_YAW_TURN_RATE: f32 = 4.2;
pub(crate) const KNOX_FIRE_RANGE: f32 = 40.0;
pub(crate) const KNOX_MIN_FIRE_INTERVAL: f32 = 0.45;
pub(crate) const KNOX_DAMAGE_MULTIPLIER: f32 = 0.5;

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
            Self::ChassisTransfer(kind) => match kind.faction() {
                crate::frame::Faction::ContinentalMilitia => KnoxBarkKey::ChassisTransferMinuteman,
                crate::frame::Faction::OrbitalCrown => KnoxBarkKey::ChassisTransferRoyalDragoon,
            },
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
        for entry in &catalog.entries {
            if !entry.pitch_hz.is_finite() || entry.pitch_hz <= 0.0 {
                return Err(EngineError::Ron(format!(
                    "knox_barks {:?} pitch_hz must be finite and > 0",
                    entry.trigger
                )));
            }
            if !entry.duration_sec.is_finite() || entry.duration_sec <= 0.0 {
                return Err(EngineError::Ron(format!(
                    "knox_barks {:?} duration_sec must be finite and > 0",
                    entry.trigger
                )));
            }
            if !entry.cooldown_sec.is_finite() || entry.cooldown_sec < 0.0 {
                return Err(EngineError::Ron(format!(
                    "knox_barks {:?} cooldown_sec must be finite and >= 0",
                    entry.trigger
                )));
            }
            if entry.lines.is_empty() || entry.lines.iter().all(|l| l.trim().is_empty()) {
                return Err(EngineError::Ron(format!(
                    "knox_barks {:?} must contain at least one non-empty line",
                    entry.trigger
                )));
            }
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
    pub target_name: Option<&'static str>,
    pub priority_target: bool,
    pub guard_anchor: Option<Vec3>,
    pub embark_ready: bool,
}

/// Internal runtime state machine for Knox's ownership state, path cache, and bark cooldowns.
pub(crate) struct KnoxRuntime {
    state: KnoxCoreState,
    posture: KnoxPosture,
    guard_anchor: Option<Vec3>,
    pub contact: Option<crate::sim::KnoxContact>,
    path: Vec<Vec3>,
    path_timer: f32,
    embark_ready: bool,
    heavy_damage_barked: bool,
    bark_cooldowns: HashMap<KnoxBarkKey, f32>,
    bark_cursor: HashMap<KnoxBarkKey, usize>,
}

impl KnoxRuntime {
    pub fn new(initial_core: Option<LanternCoreId>) -> Self {
        Self {
            state: KnoxCoreState::CarriedByPilot {
                core: initial_core.unwrap_or(LanternCoreId(1)),
            },
            posture: KnoxPosture::Follow,
            guard_anchor: None,
            contact: None,
            path: Vec::new(),
            path_timer: 0.0,
            embark_ready: false,
            heavy_damage_barked: false,
            bark_cooldowns: HashMap::new(),
            bark_cursor: HashMap::new(),
        }
    }

    pub fn state(&self) -> KnoxCoreState {
        self.state
    }

    pub fn posture(&self) -> KnoxPosture {
        self.posture
    }

    pub fn controls_frame(&self, frame_id: u32) -> bool {
        matches!(
            self.state,
            KnoxCoreState::PilotedByPlayer { frame_id: id, .. }
                | KnoxCoreState::AutonomousFrame { frame_id: id, .. }
                if id == frame_id
        )
    }

    pub fn is_autonomous_frame(&self, frame_id: u32) -> bool {
        matches!(
            self.state,
            KnoxCoreState::AutonomousFrame { frame_id: id, .. } if id == frame_id
        )
    }

    pub fn set_embark_ready(&mut self, ready: bool) {
        self.embark_ready = ready;
    }

    /// Marks the heavy-damage Core bark as triggered, returning `true` only on first crossing.
    pub fn latch_heavy_damage_bark(&mut self) -> bool {
        if self.heavy_damage_barked {
            false
        } else {
            self.heavy_damage_barked = true;
            true
        }
    }

    pub(crate) fn clear_nav_state(&mut self) {
        self.contact = None;
        self.path.clear();
        self.path_timer = 0.0;
        self.embark_ready = false;
    }

    pub fn transition_to_carried(&mut self, core: LanternCoreId) {
        self.state = KnoxCoreState::CarriedByPilot { core };
        self.clear_nav_state();
        self.heavy_damage_barked = false;
    }

    pub fn transition_to_piloted(&mut self, core: LanternCoreId, frame_id: u32) {
        self.state = KnoxCoreState::PilotedByPlayer { core, frame_id };
        self.clear_nav_state();
        self.heavy_damage_barked = false;
    }

    pub fn transition_to_autonomous(&mut self, core: LanternCoreId, frame_id: u32, anchor: Vec3) {
        self.state = KnoxCoreState::AutonomousFrame {
            core,
            frame_id,
            posture: self.posture,
        };
        self.clear_nav_state();
        self.guard_anchor = Some(anchor);
    }

    pub fn reset_for_scene(&mut self, carried_core: Option<LanternCoreId>) {
        if let Some(core) = carried_core {
            self.state = KnoxCoreState::CarriedByPilot { core };
        }
        self.guard_anchor = None;
        self.clear_nav_state();
        self.heavy_damage_barked = false;
    }

    /// Applies a tactical posture order when Knox is operating autonomously.
    /// Returns `true` if Knox accepted the order.
    pub fn apply_posture_order(&mut self, posture: KnoxPosture, guard_anchor: Option<Vec3>) -> bool {
        let KnoxCoreState::AutonomousFrame {
            core, frame_id, ..
        } = self.state
        else {
            return false;
        };
        self.posture = posture;
        self.state = KnoxCoreState::AutonomousFrame {
            core,
            frame_id,
            posture,
        };
        self.clear_nav_state();
        if posture == KnoxPosture::Guard
            && let Some(anchor) = guard_anchor
        {
            self.guard_anchor = Some(anchor);
        }
        true
    }

    /// Computes `(raw_goal, standoff)` for the active autonomous posture.
    pub fn navigation_goal(
        &mut self,
        posture: KnoxPosture,
        frame_pos: Vec3,
        pilot_pos: Vec3,
        target_pos: Option<Vec3>,
    ) -> (Option<Vec3>, f32) {
        match posture {
            KnoxPosture::Follow => (Some(pilot_pos), KNOX_FOLLOW_STANDOFF),
            KnoxPosture::Guard => {
                let anchor = self.guard_anchor.unwrap_or(frame_pos);
                self.guard_anchor = Some(anchor);
                (Some(anchor), KNOX_GUARD_STANDOFF)
            }
            KnoxPosture::Suppress => {
                if let Some(t_pos) = target_pos {
                    let away = Vec3::new(frame_pos.x - t_pos.x, 0.0, frame_pos.z - t_pos.z)
                        .normalize_or(Vec3::Z);
                    (
                        Some(Vec3::new(t_pos.x, 0.05, t_pos.z) + away * KNOX_SUPPRESS_GOAL_DIST),
                        KNOX_SUPPRESS_STANDOFF,
                    )
                } else {
                    (None, 0.0)
                }
            }
            KnoxPosture::Hold => (None, 0.0),
            KnoxPosture::Embark => (Some(pilot_pos), 3.4),
        }
    }

    /// Queries the `7.0m` Frame navmap (snapping both start and goal) and returns horizontal steering.
    /// When a navmap is present and no path exists, clears the path instead of steering blind straight-line.
    pub fn steer_toward(
        &mut self,
        frame_pos: Vec3,
        raw_goal: Option<Vec3>,
        standoff: f32,
        nav_maps: Option<&DualScaleNavMaps>,
    ) -> Vec3 {
        let Some(goal_pos) = raw_goal else {
            self.path.clear();
            return Vec3::ZERO;
        };
        let snapped_goal = nav_maps
            .and_then(|n| n.frame.nearest_point(goal_pos))
            .unwrap_or(goal_pos);
        let dist_to_goal = Vec3::new(
            snapped_goal.x - frame_pos.x,
            0.0,
            snapped_goal.z - frame_pos.z,
        )
        .length();
        if dist_to_goal <= standoff {
            self.path.clear();
            return Vec3::ZERO;
        }
        if self.path_timer <= 0.0 || self.path.is_empty() {
            self.path_timer = KNOX_REPATH_INTERVAL_SEC;
            if let Some(nav) = nav_maps {
                self.path = nav
                    .frame
                    .find_path_to_closest_reachable(frame_pos, goal_pos)
                    .unwrap_or_default();
            } else {
                self.path = vec![snapped_goal];
            }
        }
        while let Some(&wp) = self.path.first() {
            let to_wp = Vec3::new(wp.x - frame_pos.x, 0.0, wp.z - frame_pos.z);
            if to_wp.length() <= KNOX_WAYPOINT_TOLERANCE {
                self.path.remove(0);
            } else {
                return to_wp.normalize();
            }
        }
        Vec3::ZERO
    }

    pub fn tick_timers(&mut self, dt: f32) {
        self.path_timer = (self.path_timer - dt).max(0.0);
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
            target_pos: self.contact.map(|c| c.point),
            target_name: self.contact.map(|c| c.name),
            priority_target: self.contact.is_some_and(|c| c.marked_until > 0),
            guard_anchor: self.guard_anchor,
            embark_ready: self.embark_ready,
        }
    }
}
