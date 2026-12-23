use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::EngineError;
use crate::frame::{Faction, FrameModelKind, FrameTuning};
use crate::frame_combat::{FrameWeaponKind, LimbSocket};
use crate::sim::HeadlessSimulation;
use crate::variants::{FrameVariantCatalog, FrameVariantSpec};

pub const STARTER_SCRAP: u32 = 120;
pub const REPAIR_SCRAP_COST: u32 = 25;
pub const SALVAGE_SCRAP_REWARD: u32 = 20;
pub const MIN_SALVAGE_DURABILITY_RATIO: f32 = 0.35;
pub const MIN_PART_MAX_DURABILITY: f32 = 40.0;
const MIN_ADD_PART_RATIO: f32 = 0.2;

/// Unique identifier for a salvaged limb/armor assembly stored in the Barn Hangar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SalvagedPartId(pub u32);

/// Multiplicative performance modifiers supplied by an installed Chassis reactor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReactorModifiers {
    pub armor_mult: f32,
    pub walk_speed_mult: f32,
    pub dash_speed_mult: f32,
    pub dash_cooldown_mult: f32,
}

/// Interchangeable Chassis reactor affecting armor, mobility, and dash cooldown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ReactorKind {
    #[default]
    #[serde(alias = "MilitiaLanternDynamo")]
    MilitiaFoundryDynamo,
    OverclockedFoundryCore,
    SalvagedCrownCapacitor,
}

impl ReactorKind {
    pub const ALL: [Self; 3] = [
        Self::MilitiaFoundryDynamo,
        Self::OverclockedFoundryCore,
        Self::SalvagedCrownCapacitor,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::MilitiaFoundryDynamo => "MILITIA FOUNDRY DYNAMO",
            Self::OverclockedFoundryCore => "OVERCLOCKED FOUNDRY CORE",
            Self::SalvagedCrownCapacitor => "SALVAGED CROWN CAPACITOR",
        }
    }

    pub fn modifiers(self) -> ReactorModifiers {
        match self {
            Self::MilitiaFoundryDynamo => ReactorModifiers {
                armor_mult: 1.00,
                walk_speed_mult: 1.00,
                dash_speed_mult: 1.00,
                dash_cooldown_mult: 1.00,
            },
            Self::OverclockedFoundryCore => ReactorModifiers {
                armor_mult: 0.94,
                walk_speed_mult: 1.14,
                dash_speed_mult: 1.18,
                dash_cooldown_mult: 0.88,
            },
            Self::SalvagedCrownCapacitor => ReactorModifiers {
                armor_mult: 1.15,
                walk_speed_mult: 1.02,
                dash_speed_mult: 1.08,
                dash_cooldown_mult: 0.92,
            },
        }
    }
}

/// Target Sector selectable for deployment from the Barn Hangar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DeploymentSector {
    #[default]
    Courtyard,
    ConcordValley,
    CoastalStarFort,
}

impl DeploymentSector {
    pub const ALL: [Self; 3] = [Self::Courtyard, Self::ConcordValley, Self::CoastalStarFort];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Courtyard => "COLONIAL COURTYARD",
            Self::ConcordValley => "CONCORD VALLEY",
            Self::CoastalStarFort => "COASTAL STAR-FORT",
        }
    }
}

/// Mounted or salvageable socket assembly descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SocketPartConfig {
    pub socket: LimbSocket,
    pub origin_kind: FrameModelKind,
    pub durability: f32,
    pub max_durability: f32,
}

impl SocketPartConfig {
    pub fn integrity_ratio(&self) -> f32 {
        if self.max_durability <= 1e-4 {
            0.0
        } else {
            (self.durability / self.max_durability).clamp(0.0, 1.0)
        }
    }

    pub fn faction(&self) -> Faction {
        self.origin_kind.faction()
    }
}

/// A salvaged limb or armor assembly stored in the Barn Hangar inventory.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SalvagedPart {
    pub id: SalvagedPartId,
    pub part: SocketPartConfig,
}

/// Persistent custom Tactical Frame loadout configured inside the Barn Hangar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChassisLoadout {
    pub base_kind: FrameModelKind,
    pub reactor: ReactorKind,
    pub primary_weapon: FrameWeaponKind,
    pub sockets: [SocketPartConfig; 6],
}

impl ChassisLoadout {
    pub fn standard(base_kind: FrameModelKind, variants: &FrameVariantCatalog) -> Self {
        let spec = variants.spec(base_kind);
        let sockets = LimbSocket::ALL.map(|socket| {
            let max_dur = socket_max_durability(socket, spec);
            SocketPartConfig {
                socket,
                origin_kind: base_kind,
                durability: max_dur,
                max_durability: max_dur,
            }
        });
        Self {
            base_kind,
            reactor: ReactorKind::MilitiaFoundryDynamo,
            primary_weapon: spec.primary_weapon,
            sockets,
        }
    }

    pub fn socket(&self, socket: LimbSocket) -> SocketPartConfig {
        self.sockets[socket as usize]
    }

    pub fn socket_mut(&mut self, socket: LimbSocket) -> &mut SocketPartConfig {
        &mut self.sockets[socket as usize]
    }

    /// Returns `(effective_durability, effective_max_durability)` with reactor armor scaling on `Core`.
    pub fn effective_socket_durability(&self, cfg: SocketPartConfig) -> (f32, f32) {
        if cfg.socket == LimbSocket::Core {
            let m = self.reactor.modifiers().armor_mult;
            (cfg.durability * m, cfg.max_durability * m)
        } else {
            (cfg.durability, cfg.max_durability)
        }
    }

    pub fn compute_effective_stats(
        &self,
        variants: &FrameVariantCatalog,
        tuning: &FrameTuning,
    ) -> EffectiveFrameStats {
        let base_spec = variants.spec(self.base_kind);
        let core_spec = variants.spec(self.socket(LimbSocket::Core).origin_kind);
        let left_arm_spec = variants.spec(self.socket(LimbSocket::LeftArm).origin_kind);
        let mods = self.reactor.modifiers();

        let max_core_armor = core_spec.max_core_armor * mods.armor_mult;
        let total_limb_integrity = self
            .sockets
            .iter()
            .map(|&s| self.effective_socket_durability(s).0)
            .sum();
        let wpn_spec = tuning.weapon_spec(self.primary_weapon);
        let weapon_dps = wpn_spec.damage / wpn_spec.fire_interval.max(0.05);

        EffectiveFrameStats {
            max_core_armor,
            total_limb_integrity,
            walk_speed: base_spec.walk_speed * mods.walk_speed_mult,
            dash_speed: base_spec.dash_speed * mods.dash_speed_mult,
            dash_cooldown: base_spec.dash_cooldown * mods.dash_cooldown_mult,
            primary_weapon: self.primary_weapon,
            weapon_dps,
            has_offhand_shield: left_arm_spec.has_offhand_shield,
            shield_damage_multiplier: if left_arm_spec.has_offhand_shield {
                left_arm_spec.shield_damage_multiplier
            } else {
                1.0
            },
        }
    }
}

fn socket_max_durability(socket: LimbSocket, spec: &FrameVariantSpec) -> f32 {
    match socket {
        LimbSocket::Head => spec.head_durability,
        LimbSocket::LeftArm | LimbSocket::RightArm => spec.arm_durability,
        LimbSocket::LeftPauldron | LimbSocket::RightPauldron => spec.pauldron_durability,
        LimbSocket::Core => spec.max_core_armor,
    }
}

fn io_err(path: &Path, source: io::Error) -> EngineError {
    EngineError::Io {
        path: path.display().to_string(),
        source,
    }
}

/// Derived combat performance computed immediately from the active `ChassisLoadout`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectiveFrameStats {
    pub max_core_armor: f32,
    pub total_limb_integrity: f32,
    pub walk_speed: f32,
    pub dash_speed: f32,
    pub dash_cooldown: f32,
    pub primary_weapon: FrameWeaponKind,
    pub weapon_dps: f32,
    pub has_offhand_shield: bool,
    pub shield_damage_multiplier: f32,
}

/// Persistent Barn Hangar profile storing active Chassis loadout, salvage inventory, unlocked gear, and scrap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BarnHangarProfile {
    pub active_loadout: ChassisLoadout,
    pub salvage_inventory: Vec<SalvagedPart>,
    pub unlocked_reactors: Vec<ReactorKind>,
    pub unlocked_weapons: Vec<FrameWeaponKind>,
    pub salvage_scrap: u32,
    pub next_part_id: u32,
    pub selected_sector: DeploymentSector,
    #[serde(skip)]
    harvested_debris_ids: HashSet<u32>,
    #[serde(skip)]
    harvested_weapon_ids: HashSet<u32>,
}

impl BarnHangarProfile {
    pub fn starter(base_kind: FrameModelKind, variants: &FrameVariantCatalog) -> Self {
        let mut profile = Self {
            active_loadout: ChassisLoadout::standard(base_kind, variants),
            salvage_inventory: Vec::new(),
            unlocked_reactors: vec![
                ReactorKind::MilitiaFoundryDynamo,
                ReactorKind::OverclockedFoundryCore,
            ],
            unlocked_weapons: vec![
                FrameWeaponKind::FrameRailMusket,
                FrameWeaponKind::RangerScatterCarbine,
                FrameWeaponKind::FoundryBreachCannon,
                FrameWeaponKind::LonghunterHeavyRailgun,
                FrameWeaponKind::ArbalestLinearCannon,
            ],
            salvage_scrap: STARTER_SCRAP,
            next_part_id: 1,
            selected_sector: DeploymentSector::Courtyard,
            harvested_debris_ids: HashSet::new(),
            harvested_weapon_ids: HashSet::new(),
        };
        // Seed three starter Orbital Crown salvage parts (RightArm, LeftArm, Head) for immediate refitting.
        profile.add_salvage_part(LimbSocket::RightArm, FrameModelKind::Arbalest, variants, 1.0);
        profile.add_salvage_part(LimbSocket::LeftArm, FrameModelKind::Aegis, variants, 0.92);
        profile.add_salvage_part(LimbSocket::Head, FrameModelKind::Spectre, variants, 0.88);
        profile
    }

    pub fn clear_sector_harvest_log(&mut self) {
        self.harvested_debris_ids.clear();
        self.harvested_weapon_ids.clear();
    }

    fn push_salvage(&mut self, part: SocketPartConfig) -> SalvagedPartId {
        let id = SalvagedPartId(self.next_part_id);
        self.next_part_id += 1;
        self.salvage_inventory.push(SalvagedPart { id, part });
        id
    }

    pub fn add_salvage_part(
        &mut self,
        socket: LimbSocket,
        origin_kind: FrameModelKind,
        variants: &FrameVariantCatalog,
        integrity_frac: f32,
    ) -> SalvagedPartId {
        let spec = variants.spec(origin_kind);
        let max_dur = socket_max_durability(socket, spec);
        let durability = (max_dur * integrity_frac.clamp(MIN_ADD_PART_RATIO, 1.0)).max(1.0);
        self.push_salvage(SocketPartConfig {
            socket,
            origin_kind,
            durability,
            max_durability: max_dur,
        })
    }

    pub fn compute_effective_stats(
        &self,
        variants: &FrameVariantCatalog,
        tuning: &FrameTuning,
    ) -> EffectiveFrameStats {
        self.active_loadout.compute_effective_stats(variants, tuning)
    }

    pub fn swap_socket_from_salvage(&mut self, part_id: SalvagedPartId) -> Result<(), EngineError> {
        let Some(idx) = self.salvage_inventory.iter().position(|p| p.id == part_id) else {
            return Err(EngineError::NotFound(format!("salvaged part {part_id:?}")));
        };
        let incoming = self.salvage_inventory.swap_remove(idx);
        let socket = incoming.part.socket;
        let displaced = self.active_loadout.socket(socket);
        self.active_loadout.sockets[socket as usize] = incoming.part;
        self.salvage_inventory.push(SalvagedPart {
            id: incoming.id,
            part: displaced,
        });
        Ok(())
    }

    pub fn set_reactor(&mut self, reactor: ReactorKind) -> bool {
        if !self.unlocked_reactors.contains(&reactor) {
            return false;
        }
        self.active_loadout.reactor = reactor;
        true
    }

    pub fn set_primary_weapon(&mut self, weapon: FrameWeaponKind) -> bool {
        if !self.unlocked_weapons.contains(&weapon) {
            return false;
        }
        self.active_loadout.primary_weapon = weapon;
        true
    }

    pub fn restore_socket_durability(&mut self) {
        for s in &mut self.active_loadout.sockets {
            s.durability = s.max_durability;
        }
    }

    pub fn repair_chassis(&mut self) -> bool {
        if self.salvage_scrap < REPAIR_SCRAP_COST {
            return false;
        }
        self.salvage_scrap -= REPAIR_SCRAP_COST;
        self.restore_socket_durability();
        true
    }

    /// Harvests each uncollected salvageable arm from `sim.severed_debris()` and dropped Frame
    /// weapon once per Sector run, unlocking `SalvagedCrownCapacitor` on first Crown salvage.
    pub fn harvest_combat_salvage(&mut self, sim: &HeadlessSimulation) -> usize {
        let new_arms: Vec<SocketPartConfig> = sim
            .severed_debris()
            .iter()
            .filter_map(|chunk| {
                let side = chunk.salvageable_arm?;
                if !self.harvested_debris_ids.insert(chunk.id) {
                    return None;
                }
                let max_dur = chunk.max_armor.max(MIN_PART_MAX_DURABILITY);
                Some(SocketPartConfig {
                    socket: side.socket(),
                    origin_kind: chunk.origin_kind,
                    durability: chunk
                        .remaining_armor
                        .max(max_dur * MIN_SALVAGE_DURABILITY_RATIO),
                    max_durability: max_dur,
                })
            })
            .collect();

        let gained = new_arms.len();
        for part in new_arms {
            if part.origin_kind.faction() == Faction::OrbitalCrown
                && !self
                    .unlocked_reactors
                    .contains(&ReactorKind::SalvagedCrownCapacitor)
            {
                self.unlocked_reactors
                    .push(ReactorKind::SalvagedCrownCapacitor);
            }
            self.push_salvage(part);
            self.salvage_scrap += SALVAGE_SCRAP_REWARD;
        }

        for drop in sim.dropped_frame_weapons() {
            if self.harvested_weapon_ids.insert(drop.id)
                && !self.unlocked_weapons.contains(&drop.kind)
            {
                self.unlocked_weapons.push(drop.kind);
            }
        }
        gained
    }

    pub fn save_ron(&self, path: impl AsRef<Path>) -> Result<(), EngineError> {
        save_ron_file(self, path)
    }

    pub fn load_ron(path: impl AsRef<Path>) -> Result<Self, EngineError> {
        load_ron_file(path)
    }
}

pub(crate) fn save_ron_file<T: Serialize>(value: &T, path: impl AsRef<Path>) -> Result<(), EngineError> {
    let path = path.as_ref();
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| io_err(parent, source))?;
    }
    let body = ron::ser::to_string_pretty(value, ron::ser::PrettyConfig::default())
        .map_err(|e| EngineError::Ron(e.to_string()))?;
    fs::write(path, body).map_err(|source| io_err(path, source))
}

pub(crate) fn load_ron_file<T: for<'de> Deserialize<'de>>(
    path: impl AsRef<Path>,
) -> Result<T, EngineError> {
    let path = path.as_ref();
    let text = fs::read_to_string(path).map_err(|source| io_err(path, source))?;
    ron::from_str(&text).map_err(|e| EngineError::Ron(e.to_string()))
}
