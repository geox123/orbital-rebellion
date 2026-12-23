use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::frame::{Faction, FrameModelKind};
use crate::knox::KnoxPosture;
use crate::scene::{CapturePointId, SectorScene, SpawnerUnitKind};

pub const DEFAULT_STARTING_TICKETS: f32 = 300.0;
pub const PILOT_MAX_HEALTH: f32 = 100.0;
pub const PILOT_RESPAWN_DURATION_SEC: f32 = 4.0;
pub const INFANTRY_MAX_HEALTH: f32 = 55.0;
pub const INFANTRY_MOVE_SPEED: f32 = 5.4;
pub const INFANTRY_FIRE_RANGE: f32 = 42.0;
pub const TICKET_BLEED_PER_EXCESS_ZONE_PER_SEC: f32 = 4.5;
pub const ZONE_CAPTURE_RATE_PER_SEC: f32 = 0.24;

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

/// Lightweight single-capsule Infantry bot fighting alongside Pilots and hero Frames.
#[derive(Clone, Debug, PartialEq)]
pub struct InfantryBotSnapshot {
    pub id: u32,
    pub faction: Faction,
    pub position: Vec3,
    pub yaw: f32,
    pub health: f32,
    pub max_health: f32,
    pub alive: bool,
    pub objective: CapturePointId,
    pub respawn_timer: f32,
}

/// Spawn record for an AI-controlled hero Tactical Frame managed by `SectorDirector`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BotFrameOrder {
    pub frame_id: u32,
    pub faction: Faction,
    pub kind: FrameModelKind,
    pub home_pos: Vec3,
    pub home_yaw: f32,
    pub objective: CapturePointId,
    pub fire_cooldown: f32,
    pub respawn_timer: f32,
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
    pub infantry: Vec<InfantryBotSnapshot>,
    pub infantry_homes: Vec<Vec3>,
    pub infantry_fire_cd: Vec<f32>,
    pub bot_frames: Vec<BotFrameOrder>,
    pub pilot_health: f32,
    pub pilot_downed: bool,
    pub pilot_respawn_timer: f32,
    pub selected_respawn: RespawnSectorChoice,
    pub ordered_objective: CapturePointId,
    pub combat_intensity: f32,
    pub home_spawn: Vec3,
    pub ai_tick_counter: u64,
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

        let mut infantry = Vec::new();
        let mut infantry_homes = Vec::new();
        let mut infantry_fire_cd = Vec::new();
        let mut next_inf_id = 1u32;
        for sp in &scene.unit_spawners {
            if matches!(sp.unit, SpawnerUnitKind::Infantry) {
                let objective = match (next_inf_id as usize) % 3 {
                    0 => CapturePointId::A,
                    1 => CapturePointId::B,
                    _ => CapturePointId::C,
                };
                infantry.push(InfantryBotSnapshot {
                    id: next_inf_id,
                    faction: sp.faction,
                    position: sp.position,
                    yaw: sp.yaw,
                    health: INFANTRY_MAX_HEALTH,
                    max_health: INFANTRY_MAX_HEALTH,
                    alive: true,
                    objective,
                    respawn_timer: 0.0,
                });
                infantry_homes.push(sp.position);
                infantry_fire_cd.push(0.4 + (next_inf_id % 7) as f32 * 0.12);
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
            infantry_homes,
            infantry_fire_cd,
            bot_frames: Vec::new(),
            pilot_health: PILOT_MAX_HEALTH,
            pilot_downed: false,
            pilot_respawn_timer: 0.0,
            selected_respawn: RespawnSectorChoice::HomeBase,
            ordered_objective: CapturePointId::B,
            combat_intensity: 0.25,
            home_spawn: scene.pilot_spawn,
            ai_tick_counter: 0,
        }
    }

    pub fn zone_pos(&self, id: CapturePointId) -> Option<Vec3> {
        self.zones.iter().find(|z| z.id == id).map(|z| z.position)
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

    pub fn snapshot(&self, abandoned_chassis_ids: Vec<u32>) -> SkirmishSnapshot {
        SkirmishSnapshot {
            militia_tickets: self.militia_tickets,
            crown_tickets: self.crown_tickets,
            outcome: self.outcome,
            zones: self.zones.clone(),
            infantry: self.infantry.clone(),
            pilot_faction: self.config.pilot_faction,
            pilot_health: self.pilot_health,
            pilot_downed: self.pilot_downed,
            pilot_respawn_timer: self.pilot_respawn_timer,
            selected_respawn: self.selected_respawn,
            ordered_objective: self.ordered_objective,
            combat_intensity: self.combat_intensity,
            active_hero_frames: self.bot_frames.len(),
            abandoned_chassis_ids,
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

            if !self.pilot_downed
                && horiz_dist(pilot_pos, zone.position) <= zone.radius
            {
                match self.config.pilot_faction {
                    Faction::ContinentalMilitia => militia_weight += 1.5,
                    Faction::OrbitalCrown => crown_weight += 1.5,
                }
            }
            for inf in &self.infantry {
                if inf.alive && horiz_dist(inf.position, zone.position) <= zone.radius {
                    match inf.faction {
                        Faction::ContinentalMilitia => militia_weight += 0.35,
                        Faction::OrbitalCrown => crown_weight += 0.35,
                    }
                }
            }
            for &(faction, pos) in frame_positions {
                if horiz_dist(pos, zone.position) <= zone.radius {
                    match faction {
                        Faction::ContinentalMilitia => militia_weight += 2.0,
                        Faction::OrbitalCrown => crown_weight += 2.0,
                    }
                }
            }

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
            self.crown_tickets =
                (self.crown_tickets - diff * self.config.ticket_bleed_per_sec * dt).max(0.0);
        } else if crown_zones > militia_zones {
            let diff = (crown_zones - militia_zones) as f32;
            self.militia_tickets =
                (self.militia_tickets - diff * self.config.ticket_bleed_per_sec * dt).max(0.0);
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

    pub fn step_infantry(&mut self, dt: f32) -> Vec<(Vec3, Vec3, Faction)> {
        self.ai_tick_counter += 1;
        let mut tracers = Vec::new();
        let count = self.infantry.len();
        let zone_positions: Vec<(CapturePointId, Vec3)> =
            self.zones.iter().map(|z| (z.id, z.position)).collect();

        // Snapshot alive positions for cheap skirmish targeting (avoid quadratic clone churn).
        let alive_snap: Vec<(u32, Faction, Vec3)> = self
            .infantry
            .iter()
            .filter(|i| i.alive)
            .map(|i| (i.id, i.faction, i.position))
            .collect();

        let mut pending_damage: Vec<(usize, f32)> = Vec::new();

        for idx in 0..count {
            if !self.infantry[idx].alive {
                self.infantry[idx].respawn_timer = (self.infantry[idx].respawn_timer - dt).max(0.0);
                if self.infantry[idx].respawn_timer == 0.0 && self.outcome == MatchOutcome::InProgress
                {
                    self.infantry[idx].alive = true;
                    self.infantry[idx].health = INFANTRY_MAX_HEALTH;
                    self.infantry[idx].position = self.infantry_homes[idx];
                }
                continue;
            }

            let obj = self.infantry[idx].objective;
            if let Some(&(_, goal)) = zone_positions.iter().find(|(id, _)| *id == obj) {
                let to_goal = Vec3::new(
                    goal.x - self.infantry[idx].position.x,
                    0.0,
                    goal.z - self.infantry[idx].position.z,
                );
                let dist = to_goal.length();
                if dist > 4.5 {
                    let dir = to_goal / dist;
                    self.infantry[idx].position += dir * INFANTRY_MOVE_SPEED * dt;
                    self.infantry[idx].yaw = (-dir.x).atan2(-dir.z);
                }
            }

            // Throttled Infantry firing ticks (every 3 ticks staggered by index).
            self.infantry_fire_cd[idx] = (self.infantry_fire_cd[idx] - dt).max(0.0);
            if self.infantry_fire_cd[idx] <= 0.0
                && (self.ai_tick_counter + idx as u64).is_multiple_of(3)
                && self.outcome == MatchOutcome::InProgress
            {
                let my_pos = self.infantry[idx].position;
                let my_faction = self.infantry[idx].faction;
                if let Some(&(target_id, _, target_pos)) = alive_snap
                    .iter()
                    .filter(|(_, f, p)| *f != my_faction && horiz_dist(my_pos, *p) <= INFANTRY_FIRE_RANGE)
                    .min_by(|a, b| {
                        (a.2 - my_pos)
                            .length_squared()
                            .total_cmp(&(b.2 - my_pos).length_squared())
                    })
                {
                    self.infantry_fire_cd[idx] = 0.85;
                    if let Some(t_idx) = self.infantry.iter().position(|i| i.id == target_id) {
                        pending_damage.push((t_idx, 9.0));
                    }
                    tracers.push((my_pos + Vec3::Y * 1.25, target_pos + Vec3::Y * 1.15, my_faction));
                }
            }
        }

        for (t_idx, dmg) in pending_damage {
            if !self.infantry[t_idx].alive {
                continue;
            }
            self.infantry[t_idx].health = (self.infantry[t_idx].health - dmg).max(0.0);
            if self.infantry[t_idx].health <= 0.0 {
                self.infantry[t_idx].alive = false;
                self.infantry[t_idx].respawn_timer = 6.0;
                match self.infantry[t_idx].faction {
                    Faction::ContinentalMilitia => {
                        self.militia_tickets = (self.militia_tickets - 1.0).max(0.0);
                    }
                    Faction::OrbitalCrown => {
                        self.crown_tickets = (self.crown_tickets - 1.0).max(0.0);
                    }
                }
            }
        }
        tracers
    }
}

fn horiz_dist(a: Vec3, b: Vec3) -> f32 {
    let dx = a.x - b.x;
    let dz = a.z - b.z;
    (dx * dx + dz * dz).sqrt()
}
