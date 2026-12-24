use std::fs;
use std::path::Path;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::EngineError;

pub const DUMMY_HALF_EXTENTS: Vec3 = Vec3::new(0.50, 0.90, 0.30);
pub const PICKUP_INTERACT_RANGE: f32 = 2.6;
pub const TRACER_LIFETIME_SEC: f32 = 0.14;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WeaponKind {
    M76MinutemanRifle,
    CrownCoilCarbine,
    PilotRailMusket,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeaponSpec {
    pub kind: WeaponKind,
    pub display_name: String,
    pub damage: f32,
    pub fire_interval: f32,
    pub magazine_size: u32,
    pub starting_reserve: u32,
    pub reload_duration: f32,
    pub recoil_pitch: f32,
    pub recoil_kick: f32,
    pub max_range: f32,
    pub automatic: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeaponCatalog {
    pub weapons: Vec<WeaponSpec>,
}

impl Default for WeaponCatalog {
    fn default() -> Self {
        Self {
            weapons: vec![
                WeaponSpec {
                    kind: WeaponKind::M76MinutemanRifle,
                    display_name: "M76 MINUTEMAN RIFLE".to_string(),
                    damage: 24.0,
                    fire_interval: 0.11,
                    magazine_size: 28,
                    starting_reserve: 112,
                    reload_duration: 1.55,
                    recoil_pitch: 0.018,
                    recoil_kick: 0.06,
                    max_range: 140.0,
                    automatic: true,
                },
                WeaponSpec {
                    kind: WeaponKind::CrownCoilCarbine,
                    display_name: "CROWN COIL CARBINE".to_string(),
                    damage: 19.0,
                    fire_interval: 0.085,
                    magazine_size: 32,
                    starting_reserve: 128,
                    reload_duration: 1.35,
                    recoil_pitch: 0.014,
                    recoil_kick: 0.045,
                    max_range: 120.0,
                    automatic: true,
                },
                WeaponSpec {
                    kind: WeaponKind::PilotRailMusket,
                    display_name: "PILOT RAIL-MUSKET".to_string(),
                    damage: 65.0,
                    fire_interval: 0.65,
                    magazine_size: 6,
                    starting_reserve: 24,
                    reload_duration: 1.90,
                    recoil_pitch: 0.045,
                    recoil_kick: 0.11,
                    max_range: 180.0,
                    automatic: false,
                },
            ],
        }
    }
}

impl WeaponCatalog {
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
        if catalog.weapons.is_empty() {
            return Err(EngineError::Ron(
                "weapons catalog must contain at least one weapon".to_string(),
            ));
        }
        Ok(catalog)
    }

    pub fn spec(&self, kind: WeaponKind) -> &WeaponSpec {
        self.weapons
            .iter()
            .find(|w| w.kind == kind)
            .unwrap_or(&self.weapons[0])
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponState {
    pub kind: WeaponKind,
    pub ammo_in_mag: u32,
    pub reserve_ammo: u32,
    pub reload_remaining: f32,
    pub fire_cooldown: f32,
    pub recoil_kick: f32,
}

impl WeaponState {
    pub fn from_spec(spec: &WeaponSpec) -> Self {
        Self {
            kind: spec.kind,
            ammo_in_mag: spec.magazine_size,
            reserve_ammo: spec.starting_reserve,
            reload_remaining: 0.0,
            fire_cooldown: 0.0,
            recoil_kick: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DummySnapshot {
    pub id: u32,
    pub name: String,
    pub position: Vec3,
    pub half_extents: Vec3,
    pub health: f32,
    pub max_health: f32,
    pub destroyed: bool,
    pub hit_flash: f32,
    pub destroyed_age: f32,
}

#[derive(Clone, Debug)]
pub struct DroppedWeaponSnapshot {
    pub id: u32,
    pub kind: WeaponKind,
    pub display_name: String,
    pub position: Vec3,
    pub ammo_in_mag: u32,
    pub reserve_ammo: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct TracerSnapshot {
    pub start: Vec3,
    pub end: Vec3,
    pub age: f32,
    pub lifetime: f32,
    pub hit_target: bool,
    pub weapon: WeaponKind,
}

/// First contact on the firing tick, before damage can remove the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShotContact {
    /// Index into the current SectorScene's colliders and the world-space normal.
    Scenery {
        collider: usize,
        normal: Vec3,
    },
    Armor,
    Shield,
    Dummy,
    Infantry,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CombatEvent {
    WeaponFired {
        weapon: WeaponKind,
        /// The ballistic ray starts at the Pilot's eye or the Frame's wrist.
        origin: Vec3,
        /// Matches TracerSnapshot::start even when the Pilot aims from the eye.
        muzzle: Vec3,
        end: Vec3,
        contact: Option<ShotContact>,
        hit_target: bool,
    },
    DummyDamaged {
        dummy_id: u32,
        damage: f32,
        remaining_health: f32,
    },
    DummyDestroyed {
        dummy_id: u32,
        position: Vec3,
    },
    ReloadStarted {
        weapon: WeaponKind,
    },
    ReloadCompleted {
        weapon: WeaponKind,
        ammo_in_mag: u32,
        reserve_ammo: u32,
    },
    WeaponPickedUp {
        equipped: WeaponKind,
        dropped: WeaponKind,
    },
}

/// Slab-method ray vs. axis-aligned bounding box intersection returning time-of-impact in `[0, max_toi]`.
pub fn ray_aabb_toi(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3, max_toi: f32) -> Option<f32> {
    let mut t_min = 0.0_f32;
    let mut t_max = max_toi;
    for axis in 0..3 {
        let o = origin[axis];
        let d = dir[axis];
        let b_min = min[axis];
        let b_max = max[axis];
        if d.abs() < 1e-6 {
            if o < b_min || o > b_max {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (b_min - o) * inv;
            let mut t2 = (b_max - o) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_min = t_min.max(t1);
            t_max = t_max.min(t2);
            if t_min > t_max {
                return None;
            }
        }
    }
    (t_min >= 0.0 && t_min <= max_toi).then_some(t_min)
}
