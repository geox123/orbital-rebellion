//! Solo opposition orders and direct fire. Network matches have their own
//! targeting and continue to use the shared movement and capture simulation.
use super::*;
use crate::scene::CapturePointId;

mod counterfire;
mod evasion;
mod formation;
pub(crate) use evasion::Evasion;
pub(crate) use formation::Formation;
mod movement;
mod overwatch;
pub(crate) use overwatch::Overwatch;
mod reserves;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
struct FireTarget {
    index: usize,
    core: Vec3,
    priority: (bool, bool),
    distance_sq: f32,
}

const RANGE: f32 = 45.0;
const REASSESS_TICKS: u64 = 12 * 60;

pub(super) fn assault_rank(side: Faction, row: usize) -> usize {
    match side {
        Faction::OrbitalCrown => row,
        Faction::ContinentalMilitia => 3usize.saturating_sub(row),
    }
}

impl SectorDirector {
    pub(super) fn concord(&self) -> bool {
        !self.multiplayer_managed && self.infantry.iter().any(|i| i.formation_slot.is_some())
    }

    /// Give an assault enough time to cross the valley before redirecting it.
    /// Prefer retaking the Pilot's foothold, then other lost or neutral ground.
    pub(super) fn plan_assault(&mut self, sim: &HeadlessSimulation, pilot: Vec3) {
        if self.scripted_objective.is_some()
            || self.outcome != MatchOutcome::InProgress
            || !self.ai_tick_counter.is_multiple_of(REASSESS_TICKS)
            || !self.concord()
        {
            return;
        }
        let ally = self.config.pilot_faction;
        let base = match ally {
            Faction::ContinentalMilitia => CapturePointId::C,
            Faction::OrbitalCrown => CapturePointId::A,
        };
        if self.ai_tick_counter == 0 && !self.squad_ordered {
            // Keep each friendly row together on the opening advance. A
            // pre-deployment squad order will already have assigned everyone.
            let home = if base == CapturePointId::C {
                CapturePointId::A
            } else {
                CapturePointId::C
            };
            for i in self.infantry.iter_mut().filter(|i| i.snap.faction == ally) {
                if let Some(row) = i.squad_id() {
                    i.snap.objective = match row {
                        0 | 3 => CapturePointId::B,
                        1 => home,
                        _ => base,
                    };
                }
            }
        }
        let Some(target) = self
            .zones
            .iter()
            .max_by_key(|zone| {
                let occupied =
                    !self.pilot_downed && zone.within_capture_height(pilot) && zone.contains(pilot);
                let lost = zone.owner == Some(ally);
                (
                    occupied,
                    lost,
                    zone.owner.is_none(),
                    zone.id == CapturePointId::B,
                )
            })
            .map(|zone| zone.id)
        else {
            return;
        };
        let patrol = CapturePointId::ALL
            .into_iter()
            .find(|id| *id != target && *id != base)
            .unwrap_or(base);
        let lost_pair = self
            .bot_frames
            .iter()
            .filter(|b| b.faction != ally)
            .take(2)
            .all(|b| sim.armed_bot(b).is_none());
        let stalled = std::mem::take(&mut self.mill_stalled);
        if target == CapturePointId::B {
            sim.flank_mill(self, lost_pair || stalled);
            self.divert_patrol(patrol);
        }
        let reserve = if target != base && lost_pair {
            sim.assault_reserve(self, pilot, base, target, patrol)
        } else {
            None
        };
        self.deploy_opposition(base, target, patrol, 2, 2, reserve);
    }

    fn deploy_opposition(
        &mut self,
        base: CapturePointId,
        target: CapturePointId,
        patrol: CapturePointId,
        squads: usize,
        frames: usize,
        reserve: Option<u32>,
    ) {
        let ally = self.config.pilot_faction;
        let objective = |rank: usize, capacity: usize| {
            if rank < capacity {
                target
            } else if rank == capacity {
                patrol
            } else {
                base
            }
        };
        for soldier in &mut self.infantry {
            if soldier.snap.faction == ally {
                continue;
            }
            let Some(row) = soldier.squad_id() else {
                continue;
            };
            let rank = assault_rank(soldier.snap.faction, row);
            let id = if target == CapturePointId::B
                && soldier.detour.is_some_and(|plan| plan.reinforcing(patrol))
            {
                patrol
            } else {
                objective(rank, squads)
            };
            if soldier.snap.objective != id {
                soldier.snap.objective = id;
                soldier.reset_route();
            }
        }
        for (rank, bot) in self
            .bot_frames
            .iter_mut()
            .filter(|b| b.faction != ally)
            .enumerate()
        {
            let id = if reserve == Some(bot.frame_id) {
                target
            } else {
                objective(rank, frames)
            };
            if bot.objective != id {
                bot.redirect(id, self.ai_tick_counter);
            }
        }
    }

    pub(super) fn frame_post(&self, index: usize) -> Option<(Vec3, f32)> {
        let bot = &self.bot_frames[index];
        let center = self.zone_pos(bot.objective)?;
        if !self.concord() {
            return Some((center, 6.5));
        }
        if let Some(post) = bot.coordination.post(bot.objective) {
            return Some((post, 0.55));
        }
        // Rank is fixed at deployment, even if a neighbor is destroyed.
        let rank = self.bot_frames[..index]
            .iter()
            .filter(|b| b.faction == bot.faction)
            .count();
        let side = if bot.faction == Faction::OrbitalCrown {
            1.
        } else {
            -1.
        };
        let lane = if rank.is_multiple_of(2) { 1. } else { -1. };
        let (x, z) = match bot.objective {
            // Frames cannot stand under the bridge roof or inside the carrier.
            CapturePointId::A => (side * if rank < 2 { 10. } else { 14. }, lane * 7.),
            CapturePointId::B => match rank {
                0 => (side * 13., 6.),
                1 if self.scripted_objective.is_some()
                    && bot.faction != self.config.pilot_faction =>
                {
                    (side * 23., -6.)
                }
                1 => (side * 13., -5.),
                2 => (side * 17., 1.),
                _ => (side * 17., -6.),
            },
            CapturePointId::C => {
                // An attack and its defenders can reach the same side of the
                // carrier. Give them separate positions along its hull.
                let row =
                    if self.scripted_objective.is_none() && bot.faction == Faction::OrbitalCrown {
                        2.5
                    } else {
                        7.
                    };
                (if rank < 2 { -13.5 } else { 13.5 }, lane * row)
            }
        };
        Some((center + Vec3::new(x, 0., z), 0.65))
    }
}

impl HeadlessSimulation {
    /// A mission can commit existing reserves in waves. Uncommitted units
    /// defend their base and squad orders still belong to the Pilot.
    pub fn deploy_enemy_reserves(
        &mut self,
        base: CapturePointId,
        target: CapturePointId,
        squads: usize,
        frames: usize,
    ) {
        if let Some(d) = &mut self.skirmish
            && d.concord()
            && d.outcome == MatchOutcome::InProgress
            && d.zone_pos(base).is_some()
            && d.zone_pos(target).is_some()
        {
            d.scripted_objective = Some(target);
            d.deploy_opposition(base, target, base, squads, frames, None);
        }
    }

    /// Nearest armed opponent assigned to this objective. Destroying the
    /// weapon arm lets a Pilot stop an assault without destroying the Core.
    pub fn nearest_assault_frame(&self, objective: CapturePointId) -> Option<FrameSnapshot> {
        let d = self.skirmish.as_ref()?;
        let center = d.zone_pos(objective)?;
        d.bot_frames
            .iter()
            .filter(|b| b.objective == objective && b.faction != d.config.pilot_faction)
            .filter_map(|bot| self.armed_bot(bot).map(|i| self.frames[i]))
            .min_by(|a, b| {
                let distance =
                    |f: &FrameSnapshot| (f.position - center).with_y(0.).length_squared();
                distance(a).total_cmp(&distance(b))
            })
    }

    pub(super) fn clear_infantry_shot(&self, start: Vec3, end: Vec3, pilot: Option<Vec3>) -> bool {
        let delta = end - start;
        if pilot.is_some_and(|feet| {
            ray_aabb_toi(
                start,
                delta,
                feet + Vec3::new(-0.42, 0., -0.42),
                feet + Vec3::new(0.42, 1.8, 0.42),
                1.,
            )
            .is_some()
        }) {
            return false;
        }
        // The director is detached during the Infantry volley. It checks the
        // other soldiers while this trace checks the remaining world.
        let distance = delta.length();
        distance > 0.001
            && self
                .raycast_combat_targets(start, delta / distance, distance, None)
                .0
                >= distance
    }

    fn aim_bot_at(&mut self, index: usize, aim: Vec3, dt: f32) {
        let offset = self.frames[index].position - aim;
        let yaw = offset.x.atan2(offset.z);
        self.frames[index].yaw = yaw;
        self.frame_combats[index].yaw = yaw;
        self.step_frame_ik(index, aim, dt);
    }

    // Planning runs with the director detached. Apply the same allegiance
    // and mission rules to a remembered contact as to a fresh shot.
    fn bot_enemy(&self, d: &SectorDirector, bot: &BotFrameState, i: usize) -> bool {
        let frame = &self.frames[i];
        if frame.id == bot.frame_id
            || self.frame_combats[i].downed
            || frame.power == ChassisPowerState::Inert
        {
            return false;
        }
        let partner = self.knox.is_autonomous_frame(frame.id);
        if frame.occupied_by_pilot || partner {
            return bot.faction != d.config.pilot_faction
                && !d.pilot_downed
                && d.scripted_objective
                    .is_none_or(|goal| !partner && goal == bot.objective)
                && self
                    .finale
                    .as_ref()
                    .is_none_or(|f| f.prototype_frame_id != frame.id);
        }
        // An owner tag alone does not make a mission prop a combatant.
        !self.knox_controls_frame(frame.id)
            && d.bot_frames
                .iter()
                .find(|other| other.frame_id == frame.id)
                .is_some_and(|other| {
                    let owner = d
                        .frame_owner_factions
                        .get(&frame.id)
                        .copied()
                        .unwrap_or(other.faction);
                    owner != bot.faction
                })
    }

    pub(super) fn fire_bot_frames(&mut self) {
        let Some(d) = self.skirmish.as_ref() else {
            return;
        };
        if d.multiplayer_managed || d.outcome != MatchOutcome::InProgress {
            return;
        }
        let free_battle = d.scripted_objective.is_none();
        let count = d.bot_frames.len();
        let mut guards = Vec::new();
        for index in 0..count {
            let d = self.skirmish.as_ref().unwrap();
            let bot = &d.bot_frames[index];
            let id = bot.frame_id;
            let faction = bot.faction;
            if bot.fire_cooldown > 0.
                || self.stagger(id) > 0.
                || self.knox_controls_frame(id)
                || self.bot_melee_pose(id).is_some()
            {
                continue;
            }
            let Some((Some(weapon), _, false)) = self.frame_primary_weapon_info(id) else {
                continue;
            };
            let Some(shooter_index) = self.frames.iter().position(|f| {
                f.id == id && !f.occupied_by_pilot && f.power != ChassisPowerState::Inert
            }) else {
                continue;
            };
            let shooter = &self.frames[shooter_index];
            let focus = bot.coordination.focus();
            let escort_heading = bot.escort.active().then(|| yaw_basis(shooter.yaw).0);
            let can_rush = free_battle
                && !bot.escort.active()
                && !bot.evasion.maneuvering()
                && !bot.coordination.busy();
            let position = shooter.position;
            let spectre = free_battle && shooter.kind == FrameModelKind::Spectre;
            let mut candidates = Vec::new();
            for (i, (frame, combat)) in self.frames.iter().zip(&self.frame_combats).enumerate() {
                if !self.bot_enemy(d, bot, i) {
                    continue;
                }
                let dist = position.distance_squared(frame.position);
                if dist > RANGE * RANGE {
                    continue;
                }
                let core = frame.position
                    + combat.tilt_rotation() * limb_local_bounds(frame.kind, LimbSocket::Core).0;
                let threat = d.zones.iter().any(|zone| {
                    zone.id == bot.objective
                        && (zone.position - frame.position).with_y(0.).length_squared()
                            <= zone.radius * zone.radius
                });
                candidates.push(FireTarget {
                    index: i,
                    core,
                    priority: (focus != Some(frame.id), !threat),
                    distance_sq: dist,
                });
            }
            candidates.sort_unstable_by(|a, b| {
                a.priority
                    .cmp(&b.priority)
                    .then(a.distance_sq.total_cmp(&b.distance_sq))
                    .then(self.frames[a.index].id.cmp(&self.frames[b.index].id))
            });
            let mut engaged = false;
            for target in &candidates {
                let enemy = self.frames[target.index].id;
                let aim = target.core;
                if let Some(forward) = escort_heading {
                    // The riflemen already moved. The weapon can traverse
                    // forward targets without rotating their cover away.
                    if forward.dot((aim - position).with_y(0.).normalize_or_zero())
                        < std::f32::consts::FRAC_1_SQRT_2
                    {
                        continue;
                    }
                    self.step_frame_ik(shooter_index, aim, FIXED_DT);
                } else if free_battle {
                    // Solve the weapon elevation before tracing across different heights.
                    self.aim_bot_at(shooter_index, aim, FIXED_DT);
                } else {
                    let offset = position - aim;
                    self.set_frame_aim_yaw(id, offset.x.atan2(offset.z));
                }
                let (_, muzzle, _) = self.frame_primary_weapon_info(id).unwrap();
                let delta = aim - muzzle;
                let Some(dir) = delta.try_normalize() else {
                    continue;
                };
                let (distance, hit) =
                    self.raycast_combat_targets(muzzle, dir, delta.length(), Some(id));
                if !matches!(hit, Some(CombatHitTarget::FrameLimb{frame_id,..}) if frame_id == enemy)
                {
                    continue;
                }
                if can_rush && self.begin_bot_melee(shooter_index, enemy) {
                    engaged = true;
                    break;
                }
                let damage = self.frame_tuning.weapon_spec(weapon).damage * 0.25;
                self.apply_ranged_hit(hit, damage, muzzle, Some(faction));
                if free_battle {
                    let bot = &mut self.skirmish.as_mut().unwrap().bot_frames[index];
                    bot.coordination.report(enemy, aim, self.tick);
                    bot.overwatch = bot.overwatch.and_then(|plan| plan.after_shot(enemy, aim));
                }
                if free_battle
                    && matches!(
                        self.frame_primary_weapon_info(enemy),
                        Some((Some(_), _, false))
                    )
                {
                    guards.push(id);
                }
                self.push_tracer(
                    muzzle,
                    muzzle + dir * distance,
                    true,
                    frame_weapon_tracer(weapon),
                );
                engaged = true;
                break;
            }
            let retry = if engaged {
                BOT_FRAME_FIRE_INTERVAL_SEC
            } else if free_battle && self.cover_rifles(index, shooter_index, weapon) {
                self.skirmish.as_mut().unwrap().bot_frames[index].overwatch = None;
                self.frame_tuning.weapon_spec(weapon).fire_interval.max(0.4)
            } else {
                if spectre {
                    self.consider_overwatch(index, shooter_index, &candidates);
                }
                0.15
            };
            self.skirmish.as_mut().unwrap().bot_frames[index].fire_cooldown = retry;
        }
        // All shooters resolve the same volley before anyone braces for
        // return fire. Spawner order must not give the first shooter cover.
        for id in guards {
            self.set_frame_shield_raised(id, true);
        }
    }
}
