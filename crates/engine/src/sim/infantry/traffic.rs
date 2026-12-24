//! Short-range steering for friendly riflemen on the same approach.
//! Every decision in a tick reads the same positions and measured velocities.
use super::*;

#[cfg(test)]
mod tests;

const DIAMETER: f32 = RADIUS * 2.;
const COMFORT: f32 = DIAMETER + 0.14;
const HORIZON: f32 = 0.5;
const LOOKAHEAD: f32 = 0.26;
const FRAME_HORIZON: f32 = 0.48;
const STRIDE_MARGIN: f32 = 0.07;
const PARKED_SPEED: f32 = 0.5;

#[derive(Clone, Copy)]
struct Soldier {
    id: u32,
    faction: Faction,
    feet: Vec3,
    velocity: Vec3,
}

struct GroundFrame {
    faction: Faction,
    feet: Vec3,
    velocity: Vec3,
    clearance: f32,
    horizon: f32,
}

struct Neighbor {
    is_frame: bool,
    offset: Vec3,
    distance: f32,
    clearance: f32,
    horizon: f32,
    velocity: Vec3,
}

#[derive(Default)]
pub(in crate::sim) struct Traffic {
    soldiers: Vec<Soldier>,
    frames: Vec<GroundFrame>,
    nearby: Vec<Neighbor>,
}

impl SectorDirector {
    pub(crate) fn infantry_respawn(&self, idx: usize, dt: f32) -> Option<Vec3> {
        let bot = &self.infantry[idx];
        if self.multiplayer_managed
            || self.scripted_objective.is_some()
            || bot.formation_slot.is_none()
        {
            return Some(bot.home);
        }
        // The steering snapshot predates this respawn. Leave one running
        // step of room for anyone who has yet to move. Earlier respawns
        // are already alive, so they reserve their pads for this tick.
        let clearance = DIAMETER + RUN_SPEED * dt;
        let open = |pad: Vec3| {
            self.infantry.iter().all(|b| {
                let delta = b.snap.position - pad;
                !b.snap.alive
                    || delta.y.abs() > 1.5
                    || delta.with_y(0.).length_squared() >= clearance * clearance
            })
        };
        if open(bot.home) {
            return Some(bot.home);
        }
        self.infantry
            .iter()
            .filter(|b| {
                b.snap.faction == bot.snap.faction && b.formation_slot.is_some() && open(b.home)
            })
            .min_by(|a, b| {
                let distance = |b: &InfantryRuntime| b.home.distance_squared(bot.home);
                distance(a)
                    .total_cmp(&distance(b))
                    .then_with(|| a.snap.id.cmp(&b.snap.id))
            })
            .map(|b| b.home)
    }
}

impl Traffic {
    pub(in crate::sim) fn clear_lane(&self, bot: &InfantryRuntime, from: Vec3, to: Vec3) -> bool {
        self.soldiers.iter().all(|other| {
            other.id == bot.snap.id
                || other.faction != bot.snap.faction
                || crate::combat::ray_aabb_toi(
                    from,
                    to - from,
                    other.feet - Vec3::new(0.42, 0., 0.42),
                    other.feet + Vec3::new(0.42, 1.8, 0.42),
                    1.,
                )
                .is_none()
        })
    }

    pub(super) fn near_moving_frame(&self) -> bool {
        self.nearby.iter().any(|n| {
            n.is_frame && n.distance < n.clearance + 2. && n.velocity.length_squared() > 1.
        })
    }

    pub(super) fn active(&self) -> bool {
        !self.soldiers.is_empty()
    }

    pub(in crate::sim) fn snapshot(sim: &HeadlessSimulation, d: &SectorDirector) -> Self {
        if !d.concord() || d.scripted_objective.is_some() || d.outcome != MatchOutcome::InProgress {
            return Self::default();
        }
        let mut soldiers = Vec::with_capacity(d.infantry.len());
        for b in &d.infantry {
            if b.snap.alive {
                soldiers.push(Soldier {
                    id: b.snap.id,
                    faction: b.snap.faction,
                    feet: b.snap.position,
                    velocity: b.velocity,
                });
            }
        }
        // Fix the order of floating point additions even if the roster changes.
        soldiers.sort_unstable_by_key(|s| s.id);
        let mut frames = Vec::with_capacity(sim.frames.len());
        for (frame, combat) in sim.frames.iter().zip(&sim.frame_combats) {
            if combat.downed {
                continue;
            }
            let mut feet = frame.position;
            if !frame.grounded {
                if frame.velocity.y >= -0.5 {
                    continue;
                }
                // Check the terrain under a descending Frame before the
                // boots touch it. A flyover leaves the lane open.
                let fall = -frame.velocity.y * LOOKAHEAD
                    + 0.5 * sim.frame_tuning.gravity * LOOKAHEAD * LOOKAHEAD;
                let Some(y) = sim.ground_below(feet, fall) else {
                    continue;
                };
                feet.y = y;
            }
            let bot = d.bot_frames.iter().find(|b| b.frame_id == frame.id);
            let faction = bot.map_or(frame.kind.faction(), |b| b.faction);
            // A disc enclosing the outer corners of both shins also covers
            // turns between ticks. Include the rifleman's own radius.
            let extent = Vec3::new(
                escort::shin_offset(frame.kind) + escort::SHIN_HALF.x,
                0.,
                escort::SHIN_HALF.z,
            );
            let velocity = frame.velocity.with_y(0.);
            // Allow 10 cm/s of variation in the measured walk. An Arbalest
            // leaving its post cuts across other rows on a covering move.
            // Give it more room in motion without displacing posted guards.
            let speed = velocity.length();
            let crossing = frame.kind == FrameModelKind::Arbalest
                && bot.is_some_and(|b| b.covering_move(d.ai_tick_counter).is_some());
            let (stride, horizon) =
                if speed > PARKED_SPEED && (frame.kind == FrameModelKind::Aegis || crossing) {
                    if speed > sim.frame_variants.spec(frame.kind).walk_speed + 0.1 {
                        (1.1, 0.58)
                    } else if crossing {
                        (RADIUS, 0.58)
                    } else {
                        (0.8, FRAME_HORIZON)
                    }
                } else if frame.kind == FrameModelKind::Minuteman
                    && (!frame.grounded || speed > PARKED_SPEED)
                {
                    // The Minuteman plants a boot outside its standing
                    // silhouette on landing and in the following stride.
                    (RADIUS, FRAME_HORIZON)
                } else {
                    (0., FRAME_HORIZON)
                };
            frames.push(GroundFrame {
                faction,
                feet,
                velocity,
                clearance: extent.length() + RADIUS + STRIDE_MARGIN + stride,
                horizon,
            });
        }
        Self {
            soldiers,
            frames,
            nearby: Vec::new(),
        }
    }

    // Even a soldier already in position has to yield when a friendly
    // Frame is about to walk through the post.
    pub(super) fn yield_post(
        &mut self,
        queries: &QueryPipeline<'_>,
        bot: &InfantryRuntime,
        dt: f32,
    ) -> Option<Vec3> {
        let pos = bot.snap.position;
        // Pick the first crossing, then check prospective steps against
        // all nearby units and the ground. Do not pull the whole line
        // out of cover for a Frame whose stride only grazes the post.
        let mut next = f32::INFINITY;
        let mut side = Vec3::ZERO;
        for f in &self.frames {
            if f.faction != bot.snap.faction
                || (pos.y - f.feet.y).abs() > 1.5
                || f.velocity.length_squared() <= PARKED_SPEED * PARKED_SPEED
            {
                continue;
            }
            let offset = (pos - f.feet).with_y(0.);
            let time = offset.dot(f.velocity) / f.velocity.length_squared();
            if time <= 0. || time > f.horizon || time >= next {
                continue;
            }
            let clearance = f.clearance.min(1.8);
            if (offset - f.velocity * time).length_squared() > clearance * clearance {
                continue;
            }
            let lateral = f.velocity.normalize().cross(Vec3::Y);
            side = if lateral.dot(offset) >= 0. {
                lateral
            } else {
                -lateral
            };
            next = time;
        }
        if !next.is_finite() {
            return None;
        }
        // No forward direction while holding a post. Include teammates
        // on both sides in case the nearer exit runs into a wall.
        self.gather(bot, Vec3::ZERO);
        let mut best = Vec3::ZERO;
        let mut lowest = self.cost(best, dt);
        let along = side.cross(Vec3::Y);
        for dir in [
            side,
            -side,
            (side + along * 0.5).normalize(),
            (side - along * 0.5).normalize(),
            (-side + along * 0.5).normalize(),
            (-side - along * 0.5).normalize(),
            along,
            -along,
        ] {
            let v = dir * INFANTRY_MOVE_SPEED;
            let cost = self.cost(v, dt)
                + 0.08 * (v - bot.velocity).length_squared()
                    / (INFANTRY_MOVE_SPEED * INFANTRY_MOVE_SPEED);
            if cost < lowest && walk(queries, pos, v * next.min(LOOKAHEAD).max(dt)).is_some() {
                lowest = cost;
                best = v;
            }
        }
        Some(best)
    }

    // When a Frame parks on a post, step clear even if the soldier had
    // already arrived. Hold just outside it until the Frame moves on.
    pub(super) fn parked_step(
        &self,
        bot: &InfantryRuntime,
        goal: Vec3,
        zone: &CaptureZoneState,
    ) -> Option<Vec3> {
        let pos = bot.snap.position;
        let mut hold = false;
        for f in &self.frames {
            if f.faction != bot.snap.faction
                || (pos.y - f.feet.y).abs() > 1.5
                || f.velocity.length_squared() > PARKED_SPEED * PARKED_SPEED
            {
                continue;
            }
            let delta = (pos - f.feet).with_y(0.);
            let dist = delta.length();
            if dist < f.clearance - 0.08 {
                return Some(delta.normalize_or(Vec3::X) * INFANTRY_MOVE_SPEED);
            }
            hold |= dist < f.clearance + RADIUS
                && (goal - f.feet).with_y(0.).length_squared() < f.clearance * f.clearance;
        }
        // A rally point en route must never become a permanent post.
        (hold && zone.contains(pos)).then_some(Vec3::ZERO)
    }

    // Ordinary paths converge on the same expanded corner. Once a soldier
    // can walk straight to the next point, let the queue spread around it.
    pub(super) fn round_corner(&self, queries: &QueryPipeline<'_>, bot: &mut InfantryRuntime) {
        if self.soldiers.is_empty() || bot.firing_post.is_some() {
            return;
        }
        let from = bot.snap.position;
        if let [.., next, corner] = bot.path.as_slice()
            && (*corner - from).with_y(0.).length_squared() < (2. * DIAMETER).powi(2)
            && walk(queries, from, (*next - from).with_y(0.)).is_some()
        {
            bot.path.pop();
        }
    }

    // Keep riflemen first so a queue behind a stationary teammate
    // can be distinguished from an overtaking Frame.
    fn gather(&mut self, bot: &InfantryRuntime, forward: Vec3) -> usize {
        let from = bot.snap.position;
        self.nearby.clear();
        for other in &self.soldiers {
            if other.id == bot.snap.id
                || other.faction != bot.snap.faction
                || (from.y - other.feet.y).abs() > 1.5
            {
                continue;
            }
            let offset = (from - other.feet).with_y(0.);
            let d2 = offset.length_squared();
            let behind = offset.dot(forward);
            // A rifleman at the front keeps moving. The follower yields.
            if d2 > 6. * 6.
                || (behind > RADIUS && d2 > 1.)
                || (behind > 0. && forward.dot(other.velocity) >= 0. && d2 > DIAMETER * DIAMETER)
            {
                continue;
            }
            // At a crossing, mirrored choices can send both soldiers to
            // the same side. Give one a wider margin so it yields first.
            let crossing = other.velocity.length_squared() > 1.
                && forward.dot(other.velocity).abs() < 0.5 * other.velocity.length();
            let clearance = if crossing && bot.snap.id > other.id {
                COMFORT + 0.20
            } else {
                COMFORT
            };
            self.nearby.push(Neighbor {
                is_frame: false,
                offset,
                distance: d2.sqrt(),
                clearance,
                velocity: other.velocity,
                horizon: HORIZON,
            });
        }
        // A faster Frame can overtake a column from behind.
        let soldier_count = self.nearby.len();
        for f in &self.frames {
            if f.faction != bot.snap.faction || (from.y - f.feet.y).abs() > 1.5 {
                continue;
            }
            let offset = (from - f.feet).with_y(0.);
            if offset.length_squared() <= 15. * 15. {
                self.nearby.push(Neighbor {
                    is_frame: true,
                    offset,
                    distance: offset.length(),
                    velocity: f.velocity,
                    clearance: f.clearance,
                    horizon: f.horizon,
                });
            }
        }
        soldier_count
    }

    pub(super) fn steer(
        &mut self,
        queries: &QueryPipeline<'_>,
        bot: &InfantryRuntime,
        preferred: Vec3,
        dt: f32,
    ) -> Vec3 {
        if self.soldiers.is_empty() || bot.firing_post.is_some() || preferred == Vec3::ZERO {
            return preferred;
        }
        let speed = preferred.length();
        let forward = preferred / speed;
        let from = bot.snap.position;
        let soldier_count = self.gather(bot, forward);
        let risk = self.cost(preferred, dt);
        if risk < 1e-5 {
            return preferred;
        }

        let right = forward.cross(Vec3::Y);
        let deviation = |v: Vec3| {
            ((preferred - v).length_squared() + 0.08 * (v - bot.velocity).length_squared())
                / (speed * speed)
        };
        let mut best = preferred;
        let mut low = risk + deviation(preferred);
        let ahead = if bot.scatter.is_some() {
            LOOKAHEAD
        } else {
            bot.path.last().map_or(dt, |p| {
                ((*p - from).with_y(0.).length() / speed).min(LOOKAHEAD)
            })
        }
        .max(dt);
        // Equal scores favor the right on both sides of a head-on meeting.
        for rate in [1., 0.8, 0.55, 0.25] {
            for shift in [0., 0.18, -0.18, 0.38, -0.38, 0.7, -0.7] {
                if rate == 1. && shift == 0. {
                    continue;
                }
                let v = (forward + right * shift).normalize() * (speed * rate);
                let cost = self.cost(v, dt) + deviation(v);
                if cost < low && (shift == 0. || walk(queries, from, v * ahead).is_some()) {
                    best = v;
                    low = cost;
                }
            }
        }
        // A shallow turn may keep a rifleman in the path of a shin.
        if self.nearby.len() > soldier_count {
            for v in [
                right,
                -right,
                (right * 1.5 + forward).normalize(),
                (-right * 1.5 + forward).normalize(),
            ] {
                let v = v * speed;
                let cost = self.cost(v, dt) + deviation(v);
                if cost < low && walk(queries, from, v * ahead).is_some() {
                    low = cost;
                    best = v;
                }
            }
        }
        let wait = self.cost(Vec3::ZERO, dt);
        if wait + deviation(Vec3::ZERO) < low {
            // A stationary rifleman may be holding a post indefinitely.
            // Try a slow sidestep only when it is as safe as waiting.
            if self.nearby[..soldier_count].iter().any(|n| {
                n.velocity.length_squared() < 0.01
                    && n.distance < 1.3
                    && n.offset.dot(forward) < -0.5
            }) {
                let mut choice = Vec3::ZERO;
                let mut loss = wait + 0.00001;
                for dir in [right, -right] {
                    let v = dir * (0.45 * speed);
                    let risk = self.cost(v, dt);
                    if risk < loss && walk(queries, from, dir * 0.75).is_some() {
                        loss = risk;
                        choice = v;
                    }
                }
                return choice;
            }
            Vec3::ZERO
        } else {
            best
        }
    }

    fn cost(&self, velocity: Vec3, dt: f32) -> f32 {
        let mut cost = 0.;
        for n in &self.nearby {
            let relative = velocity - n.velocity;
            let time = (-n.offset.dot(relative) / relative.length_squared().max(1e-4))
                .clamp(0., n.horizon);
            let gap = (n.offset + relative * time).length();
            let margin = (n.clearance - gap).max(0.);
            cost += margin * margin * (9. + 3. * (HORIZON - time));
            if n.is_frame && n.distance < n.clearance {
                let opening = relative.dot(n.offset) / n.distance.max(0.01);
                cost += 0.4 * (1. - opening).max(0.);
            }
            if n.distance < COMFORT {
                // At closest approach a waiting pair would otherwise stay
                // together forever. Prefer to open space on the next step.
                let opening = relative.dot(n.offset) / n.distance.max(0.01);
                cost += 0.32 * (0.75 - opening).max(0.);
                if (n.offset + relative * dt).length() < n.distance.min(DIAMETER) {
                    cost += 10.;
                }
            }
        }
        cost
    }
}
