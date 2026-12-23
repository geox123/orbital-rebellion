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

pub(crate) struct InfantryRuntime {
    pub snap: InfantryBotSnapshot,
    pub home: Vec3,
    pub fire_cooldown: f32,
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
    pub combat_intensity: f32,
    pub home_spawn: Vec3,
    pub ai_tick_counter: u64,
    pub extra_allied_pilots: Vec<Vec3>,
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
        let mut next_inf_id = 1u32;
        for sp in &scene.unit_spawners {
            if matches!(sp.unit, SpawnerUnitKind::Infantry) {
                let objective = CapturePointId::ALL[(next_inf_id as usize) % CapturePointId::ALL.len()];
                infantry.push(InfantryRuntime {
                    snap: InfantryBotSnapshot {
                        id: next_inf_id,
                        faction: sp.faction,
                        position: sp.position,
                        yaw: sp.yaw,
                        health: INFANTRY_MAX_HEALTH,
                        max_health: INFANTRY_MAX_HEALTH,
                        alive: true,
                        objective,
                        respawn_timer: 0.0,
                    },
                    home: sp.position,
                    fire_cooldown: 0.4 + (next_inf_id % 7) as f32 * 0.12,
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
            combat_intensity: 0.25,
            home_spawn: scene.pilot_spawn,
            ai_tick_counter: 0,
            extra_allied_pilots: Vec::new(),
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

            if !self.pilot_downed && horiz_dist(pilot_pos, zone.position) <= zone.radius {
                match self.config.pilot_faction {
                    Faction::ContinentalMilitia => militia_weight += 1.5,
                    Faction::OrbitalCrown => crown_weight += 1.5,
                }
            }
            for &ally_pos in &self.extra_allied_pilots {
                if horiz_dist(ally_pos, zone.position) <= zone.radius {
                    match self.config.pilot_faction {
                        Faction::ContinentalMilitia => militia_weight += 1.5,
                        Faction::OrbitalCrown => crown_weight += 1.5,
                    }
                }
            }
            for inf in &self.infantry {
                if inf.snap.alive && horiz_dist(inf.snap.position, zone.position) <= zone.radius {
                    match inf.snap.faction {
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

    pub fn step_infantry(&mut self, dt: f32) -> (Vec<InfantryTracer>, Vec<usize>) {
        self.ai_tick_counter += 1;
        let mut tracers = Vec::new();
        let mut moved_indices = Vec::new();
        let count = self.infantry.len();
        let zone_positions: Vec<(CapturePointId, Vec3)> =
            self.zones.iter().map(|z| (z.id, z.position)).collect();

        let alive_snap: Vec<(u32, Faction, Vec3)> = self
            .infantry
            .iter()
            .filter(|i| i.snap.alive)
            .map(|i| (i.snap.id, i.snap.faction, i.snap.position))
            .collect();

        let mut pending_damage: Vec<(usize, f32)> = Vec::new();

        for idx in 0..count {
            if !self.infantry[idx].snap.alive {
                self.infantry[idx].snap.respawn_timer =
                    (self.infantry[idx].snap.respawn_timer - dt).max(0.0);
                if self.infantry[idx].snap.respawn_timer == 0.0
                    && self.outcome == MatchOutcome::InProgress
                {
                    self.infantry[idx].snap.alive = true;
                    self.infantry[idx].snap.health = INFANTRY_MAX_HEALTH;
                    self.infantry[idx].snap.position = self.infantry[idx].home;
                    moved_indices.push(idx);
                }
                continue;
            }

            if self.outcome == MatchOutcome::InProgress {
                let obj = self.infantry[idx].snap.objective;
                if let Some(&(_, goal)) = zone_positions.iter().find(|(id, _)| *id == obj) {
                    let to_goal = Vec3::new(
                        goal.x - self.infantry[idx].snap.position.x,
                        0.0,
                        goal.z - self.infantry[idx].snap.position.z,
                    );
                    let dist = to_goal.length();
                    if dist > 4.5 {
                        let dir_to_goal = to_goal / dist;
                        self.infantry[idx].snap.position += dir_to_goal * INFANTRY_MOVE_SPEED * dt;
                        self.infantry[idx].snap.yaw = (-dir_to_goal.x).atan2(-dir_to_goal.z);
                        moved_indices.push(idx);
                    }
                }
            }

            self.infantry[idx].fire_cooldown = (self.infantry[idx].fire_cooldown - dt).max(0.0);
            if self.infantry[idx].fire_cooldown <= 0.0
                && (self.ai_tick_counter + idx as u64).is_multiple_of(3)
                && self.outcome == MatchOutcome::InProgress
            {
                let my_pos = self.infantry[idx].snap.position;
                let my_faction = self.infantry[idx].snap.faction;
                if let Some(&(target_id, _, target_pos)) = alive_snap
                    .iter()
                    .filter(|(_, f, p)| {
                        *f != my_faction && horiz_dist(my_pos, *p) <= INFANTRY_FIRE_RANGE
                    })
                    .min_by(|a, b| {
                        (a.2 - my_pos)
                            .length_squared()
                            .total_cmp(&(b.2 - my_pos).length_squared())
                    })
                {
                    self.infantry[idx].fire_cooldown = 0.85;
                    if let Some(t_idx) = self.infantry.iter().position(|i| i.snap.id == target_id) {
                        pending_damage.push((t_idx, 9.0));
                    }
                    tracers.push(InfantryTracer {
                        start: my_pos + Vec3::Y * 1.25,
                        end: target_pos + Vec3::Y * 1.15,
                        faction: my_faction,
                    });
                }
            }
        }

        for (t_idx, dmg) in pending_damage {
            self.damage_infantry(t_idx, dmg);
        }
        (tracers, moved_indices)
    }
}

fn horiz_dist(a: Vec3, b: Vec3) -> f32 {
    let dx = a.x - b.x;
    let dz = a.z - b.z;
    (dx * dx + dz * dz).sqrt()
}
