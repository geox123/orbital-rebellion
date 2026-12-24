//! The first assault row tests a route to the Mill. After the crossing,
//! the second row can follow it and work the opposite corner.
use super::*;
use crate::skirmish::INFANTRY_FIRE_RANGE;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq)]
enum Lane {
    Single,
    Inner,
    Outer,
    Wide,
    Cover,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Rally(Option<u64>),
    Cross,
    Hold { ready_at: u64 },
    Peek { start: u64, health: f32, lane: Lane },
    Return { until: u64 },
}

#[derive(Clone, Copy)]
pub(crate) struct Flank {
    wing: f32,
    far: bool,
    approach_until: u64,
    stage: Stage,
}

const WAIT: u64 = 4 * 60;

fn side(team: Faction) -> f32 {
    match team {
        Faction::ContinentalMilitia => -1.,
        Faction::OrbitalCrown => 1.,
    }
}

impl Flank {
    pub(super) fn post(self, bot: &InfantryRuntime, mill: &CaptureZoneState) -> Vec3 {
        let lane = ((bot.formation_slot.unwrap() % 5) as f32 - 2.) * 1.4;
        let (x, z) = match self.stage {
            Stage::Rally(_) => (38., 26. + lane),
            Stage::Cross if self.far => (-4. + lane, 24. - lane),
            Stage::Hold { .. } | Stage::Return { .. } if self.far => (-4. + lane, 15.),
            Stage::Peek { lane: shot, .. } => {
                let crown = bot.snap.faction == Faction::OrbitalCrown;
                match (self.far, shot, crown) {
                    (true, Lane::Cover, _) => (-11.4, 13.4),
                    (false, Lane::Cover, _) => (12.9, 13.35),
                    (_, Lane::Wide, _) => (-11.75, 13.5),
                    (false, Lane::Single, _) => (13.5, 13.8),
                    (false, Lane::Inner, true) => (12.75, 13.),
                    (false, Lane::Inner, false) => (12.75, 13.25),
                    (false, Lane::Outer, true) => (14.25, 13.),
                    (false, Lane::Outer, false) => (14.25, 13.5),
                    (true, Lane::Outer, true) => (-9.5, 15.75),
                    (true, _, true) => (-9.75, 14.),
                    (true, Lane::Outer, false) => (-10.5, 16.5),
                    (true, _, false) => (-10.75, 14.5),
                }
            }
            Stage::Cross => (9. - lane, 24. + lane),
            Stage::Hold { .. } | Stage::Return { .. } => (8. - lane, 15.),
        };
        mill.position + Vec3::new(x * side(bot.snap.faction), 0., self.wing * z)
    }
    pub(crate) fn covering(self) -> bool {
        matches!(
            self.stage,
            Stage::Peek {
                lane: Lane::Cover,
                ..
            }
        )
    }
    pub(crate) fn checking_corner(self) -> bool {
        matches!(self.stage, Stage::Peek { .. })
    }

    pub(super) fn withdrawing(self) -> bool {
        matches!(self.stage, Stage::Return { .. })
    }

    pub(super) fn running(self) -> bool {
        !matches!(self.stage, Stage::Hold { .. })
    }
}

// A passing teammate cannot make a route look permanently safe.
fn exposure(q: &QueryPipeline<'_>, center: Vec3, sign: f32, wing: f32, reports: &[Vec3]) -> usize {
    let mut cost = 0;
    for (x, z) in [
        (32., 26.),
        (26., 25.),
        (20., 25.),
        (14., 24.),
        (9., 20.),
        (8., 15.),
    ] {
        let chest = center + Vec3::new(sign * x, 1.15, wing * z);
        for &muzzle in reports {
            let delta = chest - muzzle;
            if delta.length_squared() <= INFANTRY_FIRE_RANGE.powi(2)
                && q.cast_ray(&Ray::new(muzzle, delta), 1., true).is_none()
            {
                cost += 1;
            }
        }
    }
    cost
}

impl HeadlessSimulation {
    pub(in crate::sim) fn flank_mill(&self, d: &mut SectorDirector, redirect: bool) {
        let ally = d.config.pilot_faction;
        let Some(mill) = d
            .zones
            .iter()
            .find(|z| z.id == CapturePointId::B && z.owner == Some(ally))
        else {
            return;
        };
        let attacking = |b: &InfantryRuntime| b.snap.faction != ally && b.snap.objective == mill.id;
        if d.infantry.iter().any(|b| {
            attacking(b) && b.flank.is_none() && b.snap.alive && mill.contains(b.snap.position)
        }) {
            return;
        }
        if let Some(lead) = d.infantry.iter().find_map(|b| b.flank) {
            // Keep the road covered until three rifles have crossed the firing
            // lane. A report can expire before the crossing finishes.
            let mut across = 0;
            for b in &d.infantry {
                let Some(plan) = b.flank else { continue };
                if plan.far {
                    return;
                }
                if attacking(b)
                    && b.snap.alive
                    && !matches!(plan.stage, Stage::Rally(_))
                    && (b.snap.position.x - mill.position.x).abs() <= 30.
                {
                    across += 1;
                }
            }
            if across >= 3 {
                send_row(d, mill.position, lead.wing, true);
            }
            return;
        }
        let reports: Vec<_> = d
            .infantry
            .iter()
            .filter(|b| b.snap.faction == ally)
            .filter_map(|b| b.rifle_contact)
            .filter(|c| {
                c.objective == mill.id
                    && !mill.contains(c.victim)
                    && d.ai_tick_counter.saturating_sub(c.tick) <= 3 * 60
            })
            .map(|c| c.muzzle)
            .collect();
        if reports.len() < 3 {
            return;
        }
        d.mill_stalled = true;
        if !redirect {
            return;
        }
        let q = self.environment_query_pipeline(&DefaultQueryDispatcher);
        let sign = -side(ally);
        let cost = |wing| exposure(&q, mill.position, sign, wing, &reports);
        let north = cost(-1.);
        let south = cost(1.);
        if north.min(south) >= cost(0.) {
            return;
        }
        let wing = if north <= south { -1. } else { 1. };
        send_row(d, mill.position, wing, false);
    }
}

fn send_row(d: &mut SectorDirector, center: Vec3, wing: f32, far: bool) {
    let ally = d.config.pilot_faction;
    let sign = -side(ally);
    // Do not send soldiers back from the exposed approach.
    let can_join = |b: &InfantryRuntime| {
        b.snap.faction != ally
            && b.snap.objective == CapturePointId::B
            && b.flank.is_none()
            && b.scatter.is_none()
            && (!b.snap.alive || (b.snap.position.x - center.x) * sign >= 36.)
    };
    let Some((row, _)) = (0..4)
        .map(|row| {
            let n = d
                .infantry
                .iter()
                .filter(|b| b.squad_id() == Some(row) && can_join(b))
                .count();
            (row, n)
        })
        .filter(|&(_, n)| n >= 3)
        .max_by_key(|&(_, n)| n)
    else {
        return;
    };
    d.mill_stalled = false;
    for bot in &mut d.infantry {
        if bot.squad_id() == Some(row) && can_join(bot) {
            bot.reset_route();
            bot.flank = Some(Flank {
                wing,
                far,
                // Allow for the full respawn, assembly and sprint. After
                // a blocked approach, hand the rifle back to its row.
                approach_until: d.ai_tick_counter + 24 * 60,
                stage: Stage::Rally(None),
            });
        }
    }
}

fn redirect(bot: &mut InfantryRuntime, plan: Flank, stage: Stage) {
    bot.reset_route();
    bot.flank = Some(Flank { stage, ..plan });
}

impl SectorDirector {
    pub(in crate::sim) fn advance_flank(&mut self) {
        if !self.infantry.iter().any(|b| b.flank.is_some()) {
            return;
        }
        for far in [false, true] {
            self.advance_corner(far);
        }
        self.release_west_guard();
        self.cover_approach();
    }

    fn cover_approach(&mut self) {
        let tick = self.ai_tick_counter;
        // The two squads at the north wall can help cover Militia
        // reinforcements under fire on the road from the bridge.
        if self.config.pilot_faction != Faction::OrbitalCrown
            || !self
                .infantry
                .iter()
                .any(|b| b.detour.is_some_and(|p| p.reinforcing(CapturePointId::C)))
        {
            return;
        }
        let Some(mill) = self
            .zones
            .iter()
            .find(|z| z.id == CapturePointId::B && z.owner == Some(Faction::OrbitalCrown))
        else {
            return;
        };
        if self
            .zones
            .iter()
            .any(|z| z.id != mill.id && z.owner != Some(Faction::ContinentalMilitia))
        {
            return;
        }
        let mut reports = 0;
        let mut fresh = false;
        let mut guards = [0; 2];
        let mut choices = [None; 2];
        for (idx, bot) in self.infantry.iter().enumerate() {
            let s = &bot.snap;
            if !s.alive {
                continue;
            }
            if s.faction == Faction::OrbitalCrown {
                if let Some(c) = bot.rifle_contact
                    && c.victim.x < mill.position.x - 20.
                    && mill.contains(c.muzzle)
                    && tick.saturating_sub(c.tick) <= 72
                {
                    reports += 1;
                    fresh |= tick.saturating_sub(c.tick) <= 1;
                }
                continue;
            }
            let Some(plan) = bot.flank else { continue };
            let Stage::Hold { ready_at } = plan.stage else {
                return;
            };
            if plan.wing >= 0.
                || !mill.contains(s.position)
                || s.health > s.max_health * 0.6
                || tick < ready_at + 2 * 60
                || (plan.post(bot, mill) - s.position).with_y(0.).length() >= 0.65
            {
                return;
            }
            let corner = usize::from(plan.far);
            guards[corner] += 1;
            if s.health > s.max_health / 3. && choices[corner].is_none() {
                choices[corner] = Some(idx);
            }
        }
        if guards[0] < 2 || guards[1] < 3 || !fresh || reports < 3 {
            return;
        }
        for idx in choices.into_iter().flatten() {
            let bot = &mut self.infantry[idx];
            let plan = bot.flank.unwrap();
            let health = bot.snap.health;
            redirect(
                bot,
                plan,
                Stage::Peek {
                    start: tick,
                    health,
                    lane: Lane::Cover,
                },
            );
        }
    }

    fn release_west_guard(&mut self) {
        if self.config.pilot_faction != Faction::OrbitalCrown {
            return;
        }
        let Some(mill) = self
            .zones
            .iter()
            .find(|z| z.id == CapturePointId::B && z.owner == Some(Faction::OrbitalCrown))
        else {
            return;
        };
        let mut center = [None; 3];
        let mut posted = [0; 2];
        for (i, b) in self.infantry.iter().enumerate() {
            let Some(p) = b.flank else { continue };
            if p.wing >= 0. || !b.snap.alive || !mill.contains(b.snap.position) {
                continue;
            }
            posted[usize::from(p.far)] += 1;
            // Keep both end posts. The middle three can still take two hits
            // but are too hurt to check the corner again.
            if !p.far
                && matches!(p.stage, Stage::Hold { .. })
                && b.snap.health > b.snap.max_health / 3.
                && b.snap.health <= b.snap.max_health * 0.6
                && (b.snap.position - p.post(b, mill))
                    .with_y(0.)
                    .length_squared()
                    <= 0.65 * 0.65
            {
                let slot = b.formation_slot.unwrap() % 5;
                if (1..=3).contains(&slot) {
                    center[slot - 1] = Some(i);
                }
            }
        }
        if let [Some(left), Some(mid), Some(right)] = center
            && posted[0] == 5
            && posted[1] >= 3
        {
            self.reinforce_carrier([left, mid, right]);
        }
    }

    fn advance_corner(&mut self, far: bool) {
        let mill = self.zones.iter().find(|z| z.id == CapturePointId::B);
        let tick = self.ai_tick_counter;
        let (mut gathering, mut staged, mut deadline) = (0, 0, u64::MAX);
        let (mut guards, mut busy) = (0, false);
        let mut ready = [None; 5];
        let mut support = 0;
        for (idx, bot) in self.infantry.iter_mut().enumerate() {
            let Some(plan) = bot.flank else { continue };
            if plan.far != far {
                if bot.snap.alive
                    && matches!(
                        plan.stage,
                        Stage::Hold { .. } | Stage::Peek { .. } | Stage::Return { .. }
                    )
                    && mill.is_some_and(|z| z.contains(bot.snap.position))
                {
                    support += 1;
                }
                continue;
            }
            let Some(mill) = mill.filter(|z| {
                z.owner != Some(bot.snap.faction)
                    && bot.snap.objective == z.id
                    && bot.scatter.is_none()
                    && (tick < plan.approach_until
                        || !matches!(plan.stage, Stage::Rally(_) | Stage::Cross))
                    && self.scripted_objective.is_none()
                    && !self.multiplayer_managed
                    && self.outcome == MatchOutcome::InProgress
            }) else {
                bot.reset_route();
                bot.flank = None;
                continue;
            };
            let at_post = bot.snap.alive
                && (bot.snap.position - plan.post(bot, mill))
                    .with_y(0.)
                    .length_squared()
                    <= 0.65 * 0.65;
            match plan.stage {
                Stage::Rally(until) => {
                    gathering += 1;
                    if at_post {
                        staged += 1;
                        let end = until.unwrap_or(tick + WAIT);
                        bot.flank = Some(Flank {
                            stage: Stage::Rally(Some(end)),
                            ..plan
                        });
                        deadline = deadline.min(end);
                    }
                }
                Stage::Cross if at_post => redirect(
                    bot,
                    plan,
                    Stage::Hold {
                        ready_at: tick + 30,
                    },
                ),
                Stage::Hold { ready_at } if at_post => {
                    guards += 1;
                    // Prefer a fresh rifle nearest the corner. Its squad
                    // keeps contesting while the rifle moves into sight.
                    if tick >= ready_at && bot.snap.health > bot.snap.max_health * 0.6 {
                        let slot = bot.formation_slot.unwrap() % 5;
                        ready[slot] = Some(idx);
                    }
                }
                Stage::Peek {
                    start,
                    health,
                    lane,
                } => {
                    busy = true;
                    let fired = bot.rifle_contact.is_some_and(|c| c.tick > start);
                    if fired || bot.snap.health < health || tick >= start + 120 {
                        redirect(bot, plan, Stage::Return { until: tick + 180 });
                    } else if far
                        && at_post
                        && tick >= start + 72
                        && matches!(lane, Lane::Single | Lane::Inner)
                    {
                        // Keep the outside rifle in cover. Only the inside
                        // rifle probes wider if its first lane stays blocked.
                        redirect(
                            bot,
                            plan,
                            Stage::Peek {
                                start,
                                health,
                                lane: Lane::Wide,
                            },
                        );
                    }
                }
                Stage::Return { until } => {
                    busy = true;
                    if at_post || tick >= until {
                        redirect(
                            bot,
                            plan,
                            Stage::Hold {
                                ready_at: tick + 3 * 60,
                            },
                        );
                    }
                }
                _ => {}
            }
        }
        if staged > 0 && (staged >= gathering.min(4) || tick >= deadline) {
            for bot in &mut self.infantry {
                if let Some(plan) = bot.flank
                    && plan.far == far
                    && matches!(plan.stage, Stage::Rally(Some(_)))
                {
                    redirect(bot, plan, Stage::Cross);
                }
            }
        }
        if busy || guards < 3 {
            return;
        }
        let mut ready = ready.into_iter().flatten();
        let Some(first) = ready.next() else { return };
        let partner = ready.next().filter(|_| guards >= 4 && support >= 3);
        let mut peek = |idx: usize, lane| {
            let bot = &mut self.infantry[idx];
            let plan = bot.flank.unwrap();
            let health = bot.snap.health;
            redirect(
                bot,
                plan,
                Stage::Peek {
                    start: tick,
                    health,
                    lane,
                },
            );
        };
        if let Some(second) = partner {
            peek(first, Lane::Inner);
            peek(second, Lane::Outer);
        } else {
            peek(first, Lane::Single);
        }
    }
}
