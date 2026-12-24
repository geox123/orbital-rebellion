//! An advancing shield carrier can lead a nearby pair of rifles for the
//! opening crossing. On later moves the carrier matches the column's pace.
use super::*;

#[cfg(test)]
mod observations;
#[cfg(test)]
mod tests;

const OPENING_TICKS: u64 = 120;
const TRAIL: f32 = 3.;
const JOIN_RADIUS: f32 = 5.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Escort {
    followers: [Option<u32>; 2],
    start_yaw: f32,
    yaw: f32,
    pace: Option<f32>,
}

impl BotFrameState {
    pub(in crate::sim) fn redirect(&mut self, zone: CapturePointId, tick: u64) {
        self.reassigned = (self.objective != zone && tick >= OPENING_TICKS).then_some(tick);
        self.objective = zone;
        self.escort = Escort::default();
        self.path.clear();
        self.path_timer = 0.;
    }

    pub(in crate::sim) fn covering_move(&self, tick: u64) -> Option<u64> {
        self.reassigned
            .filter(|&start| tick.saturating_sub(start) < 25 * 60)
    }
}

impl Escort {
    pub(in crate::sim) const PACE: f32 = INFANTRY_MOVE_SPEED * 0.8;

    // The sweep may shorten or deflect the step that we planned against.
    pub(in crate::sim) fn facing(self, kind: FrameModelKind, step: Vec3, dt: f32) -> f32 {
        if self.pace.is_some() || self.yaw == self.start_yaw {
            return self.yaw;
        }
        escort_yaw(kind, self.start_yaw, self.yaw, step.with_y(0.), dt)
    }

    pub(in crate::sim) fn active(self) -> bool {
        self.pace.is_some() || self.followers.iter().any(Option::is_some)
    }

    pub(in crate::sim) fn speed(self) -> f32 {
        self.pace.unwrap_or(Self::PACE)
    }
}

fn offsets(yaw: f32, kind: FrameModelKind) -> [Vec3; 2] {
    let (forward, right) = yaw_basis(yaw);
    let rear = -forward * TRAIL;
    let side = right * shin_offset(kind);
    [rear - side, rear + side]
}

// Turning sweeps the two rifle positions through different arcs. Keep
// both within a running step even as the carrier rounds a sharp corner.
fn escort_yaw(kind: FrameModelKind, yaw: f32, desired: f32, step: Vec3, dt: f32) -> f32 {
    let delta = desired - yaw;
    let mut turn = delta.sin().atan2(delta.cos()).clamp(-3. * dt, 3. * dt);
    let start = offsets(yaw, kind);
    for _ in 0..4 {
        let end = offsets(yaw + turn, kind);
        if (0..2).all(|lane| {
            (step + end[lane] - start[lane]).length_squared() <= (RUN_SPEED * dt).powi(2)
        }) {
            return yaw + turn;
        }
        turn *= 0.5;
    }
    yaw
}

#[derive(Default)]
pub(in crate::sim) struct EscortPlan {
    slots: Vec<(u32, Vec3)>,
}

// Match the gap between the knees and boots of the two families. Individual
// strides are cosmetic, so a grounded stance supplies the headless bounds.
pub(super) const SHIN_HALF: Vec3 = Vec3::new(0.38, 1.6, 0.45);

pub(super) fn shin_offset(kind: FrameModelKind) -> f32 {
    match kind.faction() {
        Faction::ContinentalMilitia => 0.95,
        Faction::OrbitalCrown => 0.74,
    }
}

impl HeadlessSimulation {
    pub(in crate::sim) fn escort_guard(
        &self,
        d: &SectorDirector,
        idx: usize,
        dt: f32,
    ) -> Option<Escort> {
        if d.scripted_objective.is_some() || !d.concord() {
            return None;
        }
        let bot = &d.bot_frames[idx];
        if d.ai_tick_counter >= OPENING_TICKS && bot.covering_move(d.ai_tick_counter).is_none() {
            return None;
        }
        let i = self.frames.iter().position(|f| f.id == bot.frame_id)?;
        let f = &self.frames[i];
        let c = &self.frame_combats[i];
        if !c.has_offhand_shield
            || c.limb(LimbSocket::LeftArm).severed
            || c.downed
            || !f.grounded
            || f.occupied_by_pilot
            || self.knox_controls_frame(f.id)
        {
            return None;
        }
        let (goal, _) = d.frame_post(idx)?;
        if (goal - f.position).with_y(0.).length_squared() < 4. * 4. {
            return None;
        }
        let route = bot
            .path
            .iter()
            .rev()
            .map(|p| (*p - f.position).with_y(0.))
            .find(|delta| delta.length_squared() > 0.06 * 0.06)?
            .normalize();
        let desired = (-route.x).atan2(-route.z);
        if d.ai_tick_counter >= OPENING_TICKS {
            return march(d, bot, f, route, desired, dt);
        }
        let start_yaw = if bot.escort.active() { f.yaw } else { desired };
        let yaw = escort_yaw(f.kind, start_yaw, desired, route * (Escort::PACE * dt), dt);
        let (forward, side) = yaw_basis(yaw);
        let mut escort = Escort {
            start_yaw,
            yaw,
            ..Default::default()
        };
        let queries = self.environment_query_pipeline(&DefaultQueryDispatcher);
        for (lane, offset) in offsets(yaw, f.kind).into_iter().enumerate() {
            let aim = f.position + offset;
            let sign = if lane == 0 { -1. } else { 1. };
            // Keep the current rifleman on this side while the approach
            // remains open. A passing squad cannot displace the pair.
            escort.followers[lane] = d
                .infantry
                .iter()
                .filter_map(|b| {
                    let id = b.snap.id;
                    let from = b.snap.position;
                    let delta = from - f.position;
                    let dist = from.distance_squared(aim);
                    if !b.snap.alive
                        || b.snap.faction != bot.faction
                        || b.snap.objective != bot.objective
                        || b.formation_slot.is_none()
                        || b.scatter.is_some()
                        || b.firing_post.is_some()
                        || dist > JOIN_RADIUS * JOIN_RADIUS
                        || delta.dot(forward) >= -2.
                        || delta.dot(side) * sign < -0.15
                        // In the overlap at the center, leave the other
                        // lane's rifleman free to keep that assignment.
                        || bot.escort.followers[1 - lane] == Some(id)
                        || escort.followers.contains(&Some(id))
                        || d.bot_frames.iter().any(|other| {
                            other.frame_id != f.id && other.escort.followers.contains(&Some(id))
                        })
                        || walk(&queries, from, (aim - from).with_y(0.)).is_none()
                    {
                        return None;
                    }
                    Some((bot.escort.followers[lane] != Some(id), dist, id))
                })
                .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)))
                .map(|x| x.2);
        }
        escort.active().then_some(escort)
    }

    pub(in crate::sim) fn escort_plan(&self, d: &SectorDirector) -> EscortPlan {
        let mut plan = EscortPlan::default();
        if d.ai_tick_counter >= OPENING_TICKS || !d.concord() || d.scripted_objective.is_some() {
            return plan;
        }
        for bot in d.bot_frames.iter().filter(|bot| bot.escort.active()) {
            let Some(i) = self.frames.iter().position(|f| f.id == bot.frame_id) else {
                continue;
            };
            let f = &self.frames[i];
            if !f.grounded || f.boosting() || !raised_shield(&self.frame_combats[i]) {
                continue;
            }
            // Use the swept position, including any collision correction.
            for (id, offset) in bot.escort.followers.into_iter().zip(offsets(f.yaw, f.kind)) {
                let aim = f.position + offset;
                if let Some(id) = id
                    && !plan.slots.iter().any(|(_, p)| p.distance_squared(aim) < 1.)
                {
                    plan.slots.push((id, aim));
                }
            }
        }
        plan
    }

    // The normal Frame hit tests start at the waist. A rifle at shoulder
    // height can fire between the legs, but neither side shoots through one.
    pub(in crate::sim) fn legs_block_shot(&self, start: Vec3, end: Vec3) -> bool {
        self.frames.iter().zip(&self.frame_combats).any(|(f, c)| {
            if c.downed || !f.grounded {
                return false;
            }
            let local = Quat::from_rotation_y(-f.yaw);
            let from = local * (start - f.position);
            let delta = local * (end - start);
            let offset = shin_offset(f.kind);
            let half = SHIN_HALF;
            [-offset, offset].into_iter().any(|x| {
                let center = Vec3::new(x, half.y, 0.);
                ray_aabb_toi(from, delta, center - half, center + half, 1.).is_some()
            })
        })
    }
}

// The column keeps individual routes through a defended lane. Slow one
// carrier for a group, without reserving slots or drawing in stragglers.
fn march(
    d: &SectorDirector,
    bot: &BotFrameState,
    f: &FrameSnapshot,
    route: Vec3,
    desired: f32,
    dt: f32,
) -> Option<Escort> {
    if d.bot_frames
        .iter()
        .any(|b| b.faction == bot.faction && b.frame_id != bot.frame_id && b.escort.pace.is_some())
    {
        return None;
    }
    // Join within nine metres. Keep the group through a bend even when
    // the outside file has to travel farther than the inside file.
    let leading = bot.escort.pace.is_some();
    let reach = if leading { 12. } else { 9. };
    let right = route.cross(Vec3::Y);
    let mut sum = 0.;
    let mut count = 0;
    for soldier in &d.infantry {
        let snap = &soldier.snap;
        if snap.faction != bot.faction
            || !snap.alive
            || snap.objective != bot.objective
            || soldier.scatter.is_some()
            || soldier.firing_post.is_some()
            || soldier.formation_slot.is_none()
        {
            continue;
        }
        let rel = (snap.position - f.position).with_y(0.);
        let along = rel.dot(route);
        if rel.length_squared() > reach * reach || along > 6. || rel.dot(right).abs() > 9. {
            continue;
        }
        count += 1;
        sum += along;
    }
    if count < 4 {
        return None;
    }
    // Correct the mean gap over 2.5 seconds. A soldier crossing the
    // route should never cause the Frame to reverse or stop.
    let pace = (INFANTRY_MOVE_SPEED + 0.4 * (sum / count as f32 + TRAIL)).clamp(2.5, RUN_SPEED);
    let start_yaw = if leading { f.yaw } else { desired };
    let turn = desired - start_yaw;
    let yaw = start_yaw + turn.sin().atan2(turn.cos()).clamp(-3. * dt, 3. * dt);
    Some(Escort {
        pace: Some(pace),
        start_yaw,
        yaw,
        ..Default::default()
    })
}

impl EscortPlan {
    pub(in crate::sim) fn advance(
        &self,
        queries: &QueryPipeline<'_>,
        b: &mut InfantryRuntime,
        zone: &CaptureZoneState,
        dt: f32,
    ) -> bool {
        let Some((_, aim)) = self.slots.iter().find(|(id, _)| *id == b.snap.id) else {
            return false;
        };
        let delta = (*aim - b.snap.position).with_y(0.);
        let step = delta.clamp_length_max(RUN_SPEED * dt);
        let Some(next) = walk(queries, b.snap.position, step) else {
            return false;
        };
        // Only recover ground lost on the detour. A straight escort at
        // marching speed earns no extra movement toward the objective.
        let goal = formation_goal(b, zone).unwrap_or(zone.position);
        let progress =
            (goal - b.snap.position).with_y(0.).length() - (goal - next).with_y(0.).length();
        b.rejoin_distance = (b.rejoin_distance + INFANTRY_MOVE_SPEED * dt - progress)
            .clamp(0., 4. * (RUN_SPEED - INFANTRY_MOVE_SPEED));
        b.path.clear();
        b.path_timer = 0.;
        b.snap.position = next;
        if step.length_squared() > 1e-6 {
            b.snap.yaw = (-step.x).atan2(-step.z);
        }
        true
    }
}
