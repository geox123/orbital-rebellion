use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::EngineError;
use crate::frame::{Faction, FrameModelKind, FrameTuning};
use crate::frame_combat::{FrameWeaponKind, LimbSocket};
use crate::sim::HeadlessSimulation;
use crate::variants::FrameVariantCatalog;

/// Interchangeable Chassis reactor affecting armor, mobility, and dash cooldown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ReactorKind {
    #[default]
    MilitiaLanternDynamo,
    OverclockedFoundryCore,
    SalvagedCrownCapacitor,
}

impl ReactorKind {
    pub const ALL: [Self; 3] = [
        Self::MilitiaLanternDynamo,
        Self::OverclockedFoundryCore,
        Self::SalvagedCrownCapacitor,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::MilitiaLanternDynamo => "Militia Lantern Dynamo",
            Self::OverclockedFoundryCore => "Overclocked Foundry Core",
            Self::SalvagedCrownCapacitor => "Salvaged Crown Capacitor",
        }
    }

    pub fn modifiers(self) -> (f32, f32, f32, f32) {
        // (armor_mult, walk_mult, dash_mult, cooldown_mult)
        match self {
            Self::MilitiaLanternDynamo => (1.00, 1.00, 1.00, 1.00),
            Self::OverclockedFoundryCore => (0.94, 1.14, 1.18, 0.88),
            Self::SalvagedCrownCapacitor => (1.15, 1.02, 1.08, 0.92),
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
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Courtyard => "Colonial Courtyard",
            Self::ConcordValley => "Concord Valley",
            Self::CoastalStarFort => "Coastal Star-Fort",
        }
    }
}

/// A salvaged limb or armor assembly stored in the Barn Hangar inventory.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SalvagedPart {
    pub id: u32,
    pub socket: LimbSocket,
    pub origin_kind: FrameModelKind,
    pub durability: f32,
    pub max_durability: f32,
}

/// Currently mounted configuration for one socket on the active Chassis.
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
            reactor: ReactorKind::MilitiaLanternDynamo,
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
}

fn socket_max_durability(socket: LimbSocket, spec: &crate::variants::FrameVariantSpec) -> f32 {
    match socket {
        LimbSocket::Head => spec.head_durability,
        LimbSocket::LeftArm | LimbSocket::RightArm => spec.arm_durability,
        LimbSocket::LeftPauldron | LimbSocket::RightPauldron => spec.pauldron_durability,
        LimbSocket::Core => spec.max_core_armor,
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

/// Persistent Barn Hangar profile storing the active Chassis loadout, salvage inventory, and scrap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BarnHangarProfile {
    pub active_loadout: ChassisLoadout,
    pub salvage_inventory: Vec<SalvagedPart>,
    pub salvage_scrap: u32,
    pub next_part_id: u32,
    pub selected_sector: DeploymentSector,
}

impl BarnHangarProfile {
    pub fn starter(base_kind: FrameModelKind, variants: &FrameVariantCatalog) -> Self {
        let mut profile = Self {
            active_loadout: ChassisLoadout::standard(base_kind, variants),
            salvage_inventory: Vec::new(),
            salvage_scrap: 120,
            next_part_id: 1,
            selected_sector: DeploymentSector::Courtyard,
        };
        // Seed one salvaged Orbital Crown arm and one Breacher offhand arm for immediate refitting.
        profile.add_salvage_part(LimbSocket::RightArm, FrameModelKind::Arbalest, variants, 1.0);
        profile.add_salvage_part(LimbSocket::LeftArm, FrameModelKind::Aegis, variants, 0.92);
        profile.add_salvage_part(LimbSocket::Head, FrameModelKind::Spectre, variants, 0.88);
        profile
    }

    pub fn add_salvage_part(
        &mut self,
        socket: LimbSocket,
        origin_kind: FrameModelKind,
        variants: &FrameVariantCatalog,
        integrity_frac: f32,
    ) -> u32 {
        let spec = variants.spec(origin_kind);
        let max_dur = socket_max_durability(socket, spec);
        let dur = (max_dur * integrity_frac.clamp(0.2, 1.0)).max(1.0);
        let id = self.next_part_id;
        self.next_part_id += 1;
        self.salvage_inventory.push(SalvagedPart {
            id,
            socket,
            origin_kind,
            durability: dur,
            max_durability: max_dur,
        });
        id
    }

    pub fn compute_effective_stats(
        &self,
        variants: &FrameVariantCatalog,
        tuning: &FrameTuning,
    ) -> EffectiveFrameStats {
        let base_spec = variants.spec(self.active_loadout.base_kind);
        let core_spec = variants.spec(self.active_loadout.socket(LimbSocket::Core).origin_kind);
        let left_arm_spec =
            variants.spec(self.active_loadout.socket(LimbSocket::LeftArm).origin_kind);
        let (armor_mult, walk_mult, dash_mult, cd_mult) = self.active_loadout.reactor.modifiers();

        let max_core_armor = core_spec.max_core_armor * armor_mult;
        let total_limb_integrity = self
            .active_loadout
            .sockets
            .iter()
            .map(|s| {
                if s.socket == LimbSocket::Core {
                    s.durability * armor_mult
                } else {
                    s.durability
                }
            })
            .sum();
        let wpn_spec = tuning.weapon_spec(self.active_loadout.primary_weapon);
        let weapon_dps = wpn_spec.damage / wpn_spec.fire_interval.max(0.05);

        EffectiveFrameStats {
            max_core_armor,
            total_limb_integrity,
            walk_speed: base_spec.walk_speed * walk_mult,
            dash_speed: base_spec.dash_speed * dash_mult,
            dash_cooldown: base_spec.dash_cooldown * cd_mult,
            primary_weapon: self.active_loadout.primary_weapon,
            weapon_dps,
            has_offhand_shield: left_arm_spec.has_offhand_shield,
            shield_damage_multiplier: if left_arm_spec.has_offhand_shield {
                left_arm_spec.shield_damage_multiplier
            } else {
                1.0
            },
        }
    }

    pub fn swap_socket_from_salvage(&mut self, part_id: u32) -> Result<(), String> {
        let Some(idx) = self.salvage_inventory.iter().position(|p| p.id == part_id) else {
            return Err(format!("salvaged part {part_id} not found"));
        };
        let incoming = self.salvage_inventory.swap_remove(idx);
        let socket = incoming.socket;
        let displaced = self.active_loadout.socket(socket);
        self.active_loadout.sockets[socket as usize] = SocketPartConfig {
            socket,
            origin_kind: incoming.origin_kind,
            durability: incoming.durability,
            max_durability: incoming.max_durability,
        };
        self.salvage_inventory.push(SalvagedPart {
            id: incoming.id,
            socket: displaced.socket,
            origin_kind: displaced.origin_kind,
            durability: displaced.durability,
            max_durability: displaced.max_durability,
        });
        Ok(())
    }

    pub fn set_reactor(&mut self, reactor: ReactorKind) {
        self.active_loadout.reactor = reactor;
    }

    pub fn set_primary_weapon(&mut self, weapon: FrameWeaponKind) {
        self.active_loadout.primary_weapon = weapon;
    }

    pub fn repair_chassis(&mut self) {
        for s in &mut self.active_loadout.sockets {
            s.durability = s.max_durability;
        }
        self.salvage_scrap = self.salvage_scrap.saturating_sub(25);
    }

    /// Harvests salvageable severed debris and downed Frame limbs from a finished/active Sector.
    pub fn harvest_combat_salvage(&mut self, sim: &HeadlessSimulation) -> usize {
        let mut gained = 0usize;
        for chunk in sim.severed_debris() {
            if let Some(side) = chunk.salvageable_arm {
                let id = self.next_part_id;
                self.next_part_id += 1;
                let max_dur = chunk.max_armor.max(40.0);
                self.salvage_inventory.push(SalvagedPart {
                    id,
                    socket: side.socket(),
                    origin_kind: chunk.origin_kind,
                    durability: chunk.remaining_armor.max(max_dur * 0.35),
                    max_durability: max_dur,
                });
                self.salvage_scrap += 20;
                gained += 1;
            }
        }
        gained
    }

    pub fn save_ron(&self, path: impl AsRef<Path>) -> Result<(), EngineError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|source| EngineError::Io {
                path: parent.display().to_string(),
                source,
            })?;
        }
        let body = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| EngineError::Ron(e.to_string()))?;
        fs::write(path, body).map_err(|source| EngineError::Io {
            path: path.display().to_string(),
            source,
        })
    }

    pub fn load_ron(path: impl AsRef<Path>) -> Result<Self, EngineError> {
        let path = path.as_ref();
        let text = fs::read_to_string(path).map_err(|source| EngineError::Io {
            path: path.display().to_string(),
            source,
        })?;
        ron::from_str(&text).map_err(|e| EngineError::Ron(e.to_string()))
    }
}
