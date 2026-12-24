use std::collections::HashMap;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::frame::{Faction, FrameModelKind};
use crate::knox::KnoxPosture;
use crate::scene::{CapturePointId, SectorScene, SpawnerUnitKind};

mod fire;

pub const DEFAULT_STARTING_TICKETS: f32 = 300.0;
pub const PILOT_MAX_HEALTH: f32 = 100.0;
pub const PILOT_RESPAWN_DURATION_SEC: f32 = 4.0;
pub const PILOT_TICKET_COST: f32 = 2.0;
pub const INFANTRY_MAX_HEALTH: f32 = 55.0;
pub const INFANTRY_MOVE_SPEED: f32 = 5.4;
pub const INFANTRY_FIRE_RANGE: f32 = 42.0;
pub const INFANTRY_RESPAWN_SEC: f32 = 6.0;
pub const INFANTRY_TICKET_COST: f32 = 1.0;
pub const FRAME_TICKET_COST: f32 = 5.0;
pub const TICKET_BLEED_PER_EXCESS_ZONE_PER_SEC: f32 = 4.5;
pub const ZONE_CAPTURE_RATE_PER_SEC: f32 = 0.24;
pub const BOT_FRAME_REPATH_SEC: f32 = 0.5;
pub const BOT_FRAME_FIRE_INTERVAL_SEC: f32 = 1.4;

/// Configuration for a combined-arms Sector skirmish match.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkirmishConfig {
    pub starting_tickets: f32,
    pub ticket_bleed_per_sec: f32,
    pub capture_rate_per_sec: f32,
    pub respawn_delay_sec: f32,
    pub pilot_faction: Faction,
}

impl Default for SkirmishConfig {
    fn default() -> Self {
        Self {
            starting_tickets: DEFAULT_STARTING_TICKETS,
            ticket_bleed_per_sec: TICKET_BLEED_PER_EXCESS_ZONE_PER_SEC,
            capture_rate_per_sec: ZONE_CAPTURE_RATE_PER_SEC,
            respawn_delay_sec: PILOT_RESPAWN_DURATION_SEC,
            pilot_faction: Faction::ContinentalMilitia,
        }
    }
}

/// Live capture state for one `[A]` / `[B]` / `[C]` Sector objective.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptureZoneState {
    pub id: CapturePointId,
    pub title: String,
    pub position: Vec3,
    pub radius: f32,
    /// `-1.0` = full Orbital Crown, `0.0` = neutral, `+1.0` = full Continental Militia.
    pub control: f32,
    pub owner: Option<Faction>,
}

impl CaptureZoneState {
    pub(crate) fn contains(&self, position: Vec3) -> bool {
        horiz_dist(position, self.position) <= self.radius
    }

    pub(crate) fn capture_ceiling(&self) -> f32 {
        self.position.y + 8.
    }

    pub(crate) fn within_capture_height(&self, position: Vec3) -> bool {
        // Allow the mill balcony and short hops. A high flyover cannot take a ground objective.
        position.y <= self.capture_ceiling()
    }
}

/// Lightweight single-capsule Infantry bot fighting alongside Pilots and hero Frames.
#[derive(Clone, Debug, PartialEq)]
pub struct InfantryBotSnapshot {
    pub id: u32,
    /// World point to face while shouldering a rifle. This is a pose cue only.
    pub rifle_sight: Option<Vec3>,
    pub faction: Faction,
    pub position: Vec3,
    pub yaw: f32,
    pub health: f32,
    pub max_health: f32,
    pub alive: bool,
    pub objective: CapturePointId,
    pub respawn_timer: f32,
}

pub(crate) struct InfantryRuntime {
    pub snap: InfantryBotSnapshot,
    pub home: Vec3,
    pub formation_slot: Option<usize>,
    pub fire_cooldown: f32,
    pub path: Vec<Vec3>,
    pub path_timer: f32,
    pub scatter: Option<Scatter>,
    pub rejoin_distance: f32,
    pub velocity: Vec3,
    pub holding_aim: bool,
    pub rifle_contact: Option<RifleContact>,
    pub watch: Option<Vec3>,
    pub blocked_volleys: u8,
    pub firing_post: Option<FiringPost>,
    pub flank: Option<crate::sim::Flank>,
    pub detour: Option<crate::sim::Detour>,
}

// Keep the last clear shot on its shooter. A respawn starts with no report.
#[derive(Clone, Copy)]
pub(crate) struct RifleContact {
    pub tick: u64,
    pub muzzle: Vec3,
    pub victim: Vec3,
    pub objective: CapturePointId,
}

#[derive(Clone, Copy)]
pub(crate) struct FiringPost {
    pub position: Vec3,
    pub target: usize,
    pub until: u64,
}

pub(crate) struct Scatter {
    pub direction: Vec3,
    pub remaining: f32,
    pub fall_speed: f32,
}

impl InfantryRuntime {
    pub(crate) fn squad_id(&self) -> Option<usize> {
        self.formation_slot.map(|slot| slot / 5)
    }

    pub fn reset_route(&mut self) {
        self.path.clear();
        self.path_timer = 0.0;
        self.rejoin_distance = 0.;
        self.velocity = Vec3::ZERO;
        self.holding_aim = false;
        self.snap.rifle_sight = None;
        self.watch = None;
        self.blocked_volleys = 0;
        self.firing_post = None;
    }
}

/// Runtime AI state for an active hero Tactical Frame managed by `SectorDirector`.
#[derive(Clone, Debug, PartialEq)]
pub struct BotFrameState {
    pub frame_id: u32,
    pub faction: Faction,
    pub kind: FrameModelKind,
    pub objective: CapturePointId,
    pub fire_cooldown: f32,
    pub path: Vec<Vec3>,
    pub path_timer: f32,
    pub(crate) evasion: crate::sim::Evasion,
    pub(crate) overwatch: Option<crate::sim::Overwatch>,
    pub(crate) escort: crate::sim::Escort,
    pub(crate) reassigned: Option<u64>,
    pub(crate) coordination: crate::sim::Formation,
}

/// Tracer emitted by a lightweight Infantry bot shot.
#[derive(Clone, Copy, Debug)]
pub struct InfantryTracer {
    pub start: Vec3,
    pub end: Vec3,
    pub faction: Faction,
}

/// Respawn location selectable from the overhead tactical command map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum RespawnSectorChoice {
    #[default]
    HomeBase,
    Zone(CapturePointId),
}

/// Command issued from the overhead tactical map (strictly embodied Pilot — no Infantry mind-hopping).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TacticalCommand {
    SelectRespawn(RespawnSectorChoice),
    OrderSquadObjective(CapturePointId),
    OrderPartnerPosture(KnoxPosture),
    AttemptMindHopInfantry { infantry_id: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchOutcome {
    InProgress,
    Victory { winner: Faction },
}

/// Read-only snapshot of the active combined-arms skirmish match.
#[derive(Clone, Debug)]
pub struct SkirmishSnapshot {
    pub militia_tickets: f32,
    pub crown_tickets: f32,
    pub outcome: MatchOutcome,
    pub zones: Vec<CaptureZoneState>,
    pub infantry: Vec<InfantryBotSnapshot>,
    pub pilot_faction: Faction,
    pub pilot_health: f32,
    pub pilot_downed: bool,
    pub pilot_respawn_timer: f32,
    pub selected_respawn: RespawnSectorChoice,
    pub ordered_objective: CapturePointId,
    pub combat_intensity: f32,
    pub active_hero_frames: usize,
    pub abandoned_chassis_ids: Vec<u32>,
}

/// Discrete combined-arms skirmish domain events.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SkirmishEvent {
    ZoneCaptured {
        zone: CapturePointId,
        owner: Option<Faction>,
    },
    PilotDowned {
        respawn_delay_sec: f32,
    },
    PilotRespawned {
        choice: RespawnSectorChoice,
        position: Vec3,
    },
    SquadObjectiveOrdered {
        zone: CapturePointId,
    },
    MindHopRefusedEmbodiedPilot {
        infantry_id: u32,
    },
    MatchEnded {
        winner: Faction,
    },
}

/// Drives `[A]/[B]/[C]` capture zones, ticket bleed, ~40 lightweight Infantry bots,
/// hero Frame assignments, respawn timers, and strict embodied Pilot rules.
pub(crate) struct SectorDirector {
    pub config: SkirmishConfig,
    pub militia_tickets: f32,
    pub crown_tickets: f32,
    pub outcome: MatchOutcome,
    pub zones: Vec<CaptureZoneState>,
    pub infantry: Vec<InfantryRuntime>,
    pub bot_frames: Vec<BotFrameState>,
    pub pilot_health: f32,
    pub pilot_downed: bool,
    pub pilot_respawn_timer: f32,
    pub selected_respawn: RespawnSectorChoice,
    pub ordered_objective: CapturePointId,
    /// The default B selection does not commit the Pilot's opening patrols.
    pub squad_ordered: bool,
    pub mill_stalled: bool,
    // Which factions have actual capture weight on A, B and C this tick.
    presence: [(bool, bool); 3],

    pub combat_intensity: f32,
    pub home_spawn: Vec3,
    pub ai_tick_counter: u64,
    pub extra_pilots: Vec<(Vec3, Faction)>,
    pub multiplayer_managed: bool,
    /// A solo mission can take over enemy deployment at objective transitions.
    pub scripted_objective: Option<CapturePointId>,
    pub frame_owner_factions: HashMap<u32, Faction>,
}

impl SectorDirector {
    pub fn from_scene(scene: &SectorScene, config: SkirmishConfig) -> Self {
        let zones: Vec<CaptureZoneState> = scene
            .capture_zones
            .iter()
            .map(|z| CaptureZoneState {
                id: z.id,
                title: z.title.clone(),
                position: z.position,
                radius: z.radius.max(4.0),
                control: 0.0,
                owner: None,
            })
            .collect();

        // Concord's numbered pads are four rows of five per faction. Keep
        // detached soldiers on their original orders if no squad is present.
        let has_squad = |faction| {
            scene
                .unit_spawners
                .iter()
                .filter(|sp| sp.faction == faction && sp.unit == SpawnerUnitKind::Infantry)
                .nth(4)
                .is_some()
        };
        let crown = has_squad(Faction::OrbitalCrown);
        let militia = has_squad(Faction::ContinentalMilitia);
        let mut infantry = Vec::new();
        let mut next_inf_id = 1u32;
        for sp in &scene.unit_spawners {
            if matches!(sp.unit, SpawnerUnitKind::Infantry) {
                let objective =
                    CapturePointId::ALL[(next_inf_id as usize) % CapturePointId::ALL.len()];
                infantry.push(InfantryRuntime {
                    snap: InfantryBotSnapshot {
                        id: next_inf_id,
                        faction: sp.faction,
                        position: sp.position,
                        yaw: sp.yaw,
                        rifle_sight: None,
                        health: INFANTRY_MAX_HEALTH,
                        max_health: INFANTRY_MAX_HEALTH,
                        alive: true,
                        objective,
                        respawn_timer: 0.0,
                    },
                    home: sp.position,
                    formation_slot: match sp.faction {
                        Faction::OrbitalCrown if crown => sp.name.strip_prefix("Spawner_CrownInf_"),
                        Faction::ContinentalMilitia if militia => {
                            sp.name.strip_prefix("Spawner_MilitiaInf_")
                        }
                        _ => None,
                    }
                    .and_then(|number| number.parse().ok())
                    .filter(|&slot| slot < 20),
                    fire_cooldown: 0.4 + (next_inf_id % 7) as f32 * 0.12,
                    path: Vec::new(),
                    path_timer: 0.0,
                    scatter: None,
                    rejoin_distance: 0.,
                    velocity: Vec3::ZERO,
                    holding_aim: false,
                    rifle_contact: None,
                    watch: None,
                    blocked_volleys: 0,
                    firing_post: None,
                    flank: None,
                    detour: None,
                });
                next_inf_id += 1;
            }
        }

        Self {
            config,
            militia_tickets: config.starting_tickets,
            crown_tickets: config.starting_tickets,
            outcome: MatchOutcome::InProgress,
            zones,
            infantry,
            bot_frames: Vec::new(),
            pilot_health: PILOT_MAX_HEALTH,
            pilot_downed: false,
            pilot_respawn_timer: 0.0,
            selected_respawn: RespawnSectorChoice::HomeBase,
            ordered_objective: CapturePointId::B,
            squad_ordered: false,
            mill_stalled: false,
            presence: [(false, false); 3],

            combat_intensity: 0.25,
            home_spawn: scene.pilot_spawn,
            ai_tick_counter: 0,
            extra_pilots: Vec::new(),
            multiplayer_managed: false,
            scripted_objective: None,
            frame_owner_factions: HashMap::new(),
        }
    }

    pub fn zone_pos(&self, id: CapturePointId) -> Option<Vec3> {
        self.zones.iter().find(|z| z.id == id).map(|z| z.position)
    }

    pub fn deduct_tickets(&mut self, faction: Faction, amount: f32) {
        if self.outcome != MatchOutcome::InProgress {
            return;
        }
        let loss = amount.max(0.0);
        match faction {
            Faction::ContinentalMilitia => {
                self.militia_tickets = (self.militia_tickets - loss).max(0.0);
            }
            Faction::OrbitalCrown => {
                self.crown_tickets = (self.crown_tickets - loss).max(0.0);
            }
        }
    }

    pub fn damage_infantry(&mut self, idx: usize, damage: f32) -> bool {
        let Some(bot) = self.infantry.get_mut(idx) else {
            return false;
        };
        if !bot.snap.alive {
            return false;
        }
        bot.snap.health = (bot.snap.health - damage.max(0.0)).max(0.0);
        if bot.snap.health <= 0.0 {
            bot.snap.alive = false;
            bot.snap.rifle_sight = None;
            bot.flank = None;
            bot.detour = None;
            bot.rifle_contact = None;
            bot.snap.respawn_timer = INFANTRY_RESPAWN_SEC;
            let faction = bot.snap.faction;
            self.deduct_tickets(faction, INFANTRY_TICKET_COST);
        }
        true
    }

    pub fn resolve_respawn_position(&self) -> (RespawnSectorChoice, Vec3) {
        if let RespawnSectorChoice::Zone(id) = self.selected_respawn
            && let Some(zone) = self.zones.iter().find(|z| z.id == id)
            && zone.owner == Some(self.config.pilot_faction)
        {
            return (
                RespawnSectorChoice::Zone(id),
                zone.position + Vec3::new(-4.0, 0.2, 4.0),
            );
        }
        (RespawnSectorChoice::HomeBase, self.home_spawn)
    }

    pub fn snapshot(
        &self,
        active_hero_frames: usize,
        abandoned_chassis_ids: Vec<u32>,
    ) -> SkirmishSnapshot {
        SkirmishSnapshot {
            militia_tickets: self.militia_tickets,
            crown_tickets: self.crown_tickets,
            outcome: self.outcome,
            zones: self.zones.clone(),
            infantry: self.infantry.iter().map(|i| i.snap.clone()).collect(),
            pilot_faction: self.config.pilot_faction,
            pilot_health: self.pilot_health,
            pilot_downed: self.pilot_downed,
            pilot_respawn_timer: self.pilot_respawn_timer,
            selected_respawn: self.selected_respawn,
            ordered_objective: self.ordered_objective,
            combat_intensity: self.combat_intensity,
            active_hero_frames,
            abandoned_chassis_ids,
        }
    }

    pub(super) fn enemy_present(&self, id: CapturePointId, faction: Faction) -> bool {
        let (militia, crown) = self.presence[id as usize];
        match faction {
            Faction::ContinentalMilitia => crown,
            Faction::OrbitalCrown => militia,
        }
    }

    pub fn step_zones_and_tickets(
        &mut self,
        pilot_pos: Vec3,
        frame_positions: &[(Faction, Vec3)],
        dt: f32,
        events: &mut Vec<SkirmishEvent>,
    ) {
        if self.outcome != MatchOutcome::InProgress {
            return;
        }
        let mut militia_zones = 0u32;
        let mut crown_zones = 0u32;
        let mut contested_count = 0u32;

        for zone in &mut self.zones {
            let mut militia_weight = 0.0_f32;
            let mut crown_weight = 0.0_f32;

            let mut add_weight = |faction: Faction, pos: Vec3, weight: f32| {
                if zone.contains(pos) {
                    match faction {
                        Faction::ContinentalMilitia => militia_weight += weight,
                        Faction::OrbitalCrown => crown_weight += weight,
                    }
                }
            };
            if !self.multiplayer_managed
                && !self.pilot_downed
                && zone.within_capture_height(pilot_pos)
            {
                add_weight(self.config.pilot_faction, pilot_pos, 1.5);
            }
            for &(p_pos, p_faction) in &self.extra_pilots {
                add_weight(p_faction, p_pos, 1.5);
            }
            for inf in &self.infantry {
                if inf.snap.alive {
                    add_weight(inf.snap.faction, inf.snap.position, 0.35);
                }
            }
            for &(faction, pos) in frame_positions {
                if self.multiplayer_managed || zone.within_capture_height(pos) {
                    add_weight(faction, pos, 2.0);
                }
            }

            self.presence[zone.id as usize] = (militia_weight > 0., crown_weight > 0.);
            if militia_weight > 0.0 && crown_weight > 0.0 {
                contested_count += 1;
            }
            let net = (militia_weight - crown_weight).clamp(-2.5, 2.5);
            if net.abs() > 0.01 {
                zone.control =
                    (zone.control + net * self.config.capture_rate_per_sec * dt).clamp(-1.0, 1.0);
                let prev_owner = zone.owner;
                if zone.control >= 1.0 {
                    zone.owner = Some(Faction::ContinentalMilitia);
                } else if zone.control <= -1.0 {
                    zone.owner = Some(Faction::OrbitalCrown);
                } else if zone.control.abs() < 0.15 {
                    zone.owner = None;
                }
                if zone.owner != prev_owner {
                    events.push(SkirmishEvent::ZoneCaptured {
                        zone: zone.id,
                        owner: zone.owner,
                    });
                }
            }

            match zone.owner {
                Some(Faction::ContinentalMilitia) => militia_zones += 1,
                Some(Faction::OrbitalCrown) => crown_zones += 1,
                None => {}
            }
        }

        if militia_zones > crown_zones {
            let diff = (militia_zones - crown_zones) as f32;
            self.deduct_tickets(
                Faction::OrbitalCrown,
                diff * self.config.ticket_bleed_per_sec * dt,
            );
        } else if crown_zones > militia_zones {
            let diff = (crown_zones - militia_zones) as f32;
            self.deduct_tickets(
                Faction::ContinentalMilitia,
                diff * self.config.ticket_bleed_per_sec * dt,
            );
        }

        let target_intensity = (0.18 + contested_count as f32 * 0.30).clamp(0.15, 1.0);
        self.combat_intensity += (target_intensity - self.combat_intensity) * (dt * 1.4).min(1.0);

        if self.crown_tickets <= 0.0 {
            self.outcome = MatchOutcome::Victory {
                winner: Faction::ContinentalMilitia,
            };
            events.push(SkirmishEvent::MatchEnded {
                winner: Faction::ContinentalMilitia,
            });
        } else if self.militia_tickets <= 0.0 {
            self.outcome = MatchOutcome::Victory {
                winner: Faction::OrbitalCrown,
            };
            events.push(SkirmishEvent::MatchEnded {
                winner: Faction::OrbitalCrown,
            });
        }
    }

    pub fn step_infantry(
        &mut self,
        dt: f32,
        mut advance: impl FnMut(&mut InfantryRuntime, &CaptureZoneState),
        clear: impl Fn(Vec3, Vec3) -> bool,
    ) -> Vec<InfantryTracer> {
        self.ai_tick_counter += 1;
        let active = self.outcome == MatchOutcome::InProgress;
        let mut ready = Vec::new();
        for idx in 0..self.infantry.len() {
            if let Some(post) = self.infantry[idx].firing_post
                && (self.multiplayer_managed
                    || self.scripted_objective.is_some()
                    || self.ai_tick_counter >= post.until
                    || !self.infantry[idx].snap.alive
                    || self.infantry[idx].scatter.is_some()
                    || self.infantry.get(post.target).is_none_or(|b| !b.snap.alive))
            {
                self.infantry[idx].reset_route();
            }
            let bot = &mut self.infantry[idx];
            if !bot.snap.alive {
                bot.snap.respawn_timer = (bot.snap.respawn_timer - dt).max(0.0);
                if bot.snap.respawn_timer == 0.0 && active {
                    let Some(position) = self.infantry_respawn(idx, dt) else {
                        continue;
                    };
                    let bot = &mut self.infantry[idx];
                    bot.snap.alive = true;
                    bot.snap.health = INFANTRY_MAX_HEALTH;
                    bot.snap.position = position;
                    bot.scatter = None;
                    bot.reset_route();
                }
                continue;
            }

            if !active {
                continue;
            }
            if let Some(zone) = self.zones.iter().find(|zone| zone.id == bot.snap.objective) {
                advance(bot, zone);
            }

            if !self.multiplayer_managed {
                bot.fire_cooldown = (bot.fire_cooldown - dt).max(0.0);
                if bot.fire_cooldown == 0.0
                    && bot.scatter.is_none()
                    && (self.ai_tick_counter + idx as u64).is_multiple_of(3)
                {
                    ready.push(idx);
                }
            }
        }

        // Resolve the volley after everyone moves, including potential blockers.
        fire::volley(self, ready, clear)
    }
}

fn horiz_dist(a: Vec3, b: Vec3) -> f32 {
    let dx = a.x - b.x;
    let dz = a.z - b.z;
    (dx * dx + dz * dz).sqrt()
}
