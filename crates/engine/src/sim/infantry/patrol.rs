//! A patrol cut off by fire from Foundry Mill can skirt the northern
//! hillside while the assault squads keep the Mill occupied.
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Leg {
    Climb,
    Gather(u64),
    Traverse,
    Approach,
    Guard,
}

#[derive(Clone, Copy)]
pub(crate) struct Detour {
    objective: CapturePointId,
    leg: Leg,
    deadline: u64,
    reinforcement_lane: Option<i8>,
}

impl Detour {
    pub(super) fn post(self, bot: &InfantryRuntime) -> Vec3 {
        if let Some(lane) = self.reinforcement_lane {
            let k = f32::from(lane);
            let north = -52. + 1.5 * k;
            let (x, z) = match self.leg {
                Leg::Climb | Leg::Gather(_) => (-7. + 1.5 * k, north),
                Leg::Traverse => (41., north),
                Leg::Approach | Leg::Guard => (54.5 - 1.5 * k, -15.6 + 0.3 * k),
            };
            return Vec3::new(x, bot.snap.position.y, z);
        }
        let k = (bot.formation_slot.unwrap() % 5) as f32 - 2.;
        let north = -54. - 1.3 * k;
        let eastbound = self.objective == CapturePointId::C;
        let (x, z) = match self.leg {
            Leg::Climb | Leg::Gather(_) => (if eastbound { -22. } else { 23. }, north),
            Leg::Traverse => (if eastbound { 36. } else { -42. }, north),
            Leg::Approach | Leg::Guard if eastbound => (55.8 + 1.35 * k, -12.4 - 0.3 * k),
            Leg::Approach | Leg::Guard => (-42. - 1.3 * k, -6.5),
        };
        Vec3::new(x, bot.snap.position.y, z)
    }

    pub(in crate::sim) fn reinforcing(self, patrol: CapturePointId) -> bool {
        self.reinforcement_lane.is_some() && self.objective == patrol
    }

    pub(super) fn running(self) -> bool {
        self.leg != Leg::Guard
    }
}

impl SectorDirector {
    pub(in crate::sim) fn divert_patrol(&mut self, patrol: CapturePointId) {
        let ally = self.config.pilot_faction;
        let Some(mill) = self
            .zones
            .iter()
            .find(|z| z.id == CapturePointId::B && z.owner == Some(ally))
        else {
            return;
        };
        let Some(goal) = self
            .zones
            .iter()
            .find(|z| z.id == patrol && z.owner.is_none_or(|owner| owner == ally))
        else {
            return;
        };
        let assigned = |b: &InfantryRuntime| {
            b.snap.faction != ally
                && b.snap.objective == patrol
                && b.squad_id()
                    .is_some_and(|row| crate::sim::tactics::assault_rank(b.snap.faction, row) == 2)
        };
        if !self.infantry.iter().any(|b| b.flank.is_some())
            || self.infantry.iter().any(|b| {
                b.detour.is_some()
                    || (assigned(b) && b.snap.alive && goal.contains(b.snap.position))
            })
        {
            return;
        }
        let fire = self
            .infantry
            .iter()
            .filter(|b| b.snap.faction == ally)
            .filter_map(|b| b.rifle_contact)
            .filter(|c| {
                c.objective == patrol
                    && mill.contains(c.muzzle)
                    && self.ai_tick_counter.saturating_sub(c.tick) <= 3 * 60
            })
            .take(3)
            .count();
        if fire < 3 {
            return;
        }
        let home = if patrol == CapturePointId::C { -1. } else { 1. };
        let can_turn = |b: &InfantryRuntime| {
            assigned(b)
                && b.scatter.is_none()
                && b.flank.is_none()
                && (!b.snap.alive || b.snap.position.x * home >= 36.)
        };
        if self.infantry.iter().filter(|b| can_turn(b)).count() < 3 {
            return;
        }
        for b in &mut self.infantry {
            if can_turn(b) {
                b.reset_route();
                b.detour = Some(Detour {
                    objective: patrol,
                    leg: Leg::Climb,
                    deadline: self.ai_tick_counter + 42 * 60,
                    reinforcement_lane: None,
                });
            }
        }
    }

    // A fresh shot into the Carrier can disappear before the next squad order.
    // The west corner has a covered exit behind the Mill's north wall.
    pub(super) fn reinforce_carrier(&mut self, lanes: [usize; 3]) {
        use CapturePointId::{A, C};
        let held = |id| {
            self.zones
                .iter()
                .find(|z| z.id == id && z.owner == Some(Faction::ContinentalMilitia))
        };
        let Some(carrier) = held(C) else { return };
        if held(A).is_none()
            || !self.infantry.iter().any(|b| {
                b.snap.faction == Faction::OrbitalCrown
                    && b.rifle_contact.is_some_and(|c| {
                        c.objective == C
                            && carrier.contains(c.victim)
                            && self.ai_tick_counter.saturating_sub(c.tick) <= 3 * 60
                    })
            })
        {
            return;
        }
        let mut guarded = false;
        for b in &self.infantry {
            let Some(plan) = b.detour else { continue };
            if plan.reinforcing(C) || matches!(plan.leg, Leg::Climb | Leg::Gather(_)) {
                return;
            }
            guarded |= plan.objective == C
                && b.snap.alive
                && plan.leg == Leg::Guard
                && carrier.contains(b.snap.position);
        }
        if !guarded {
            return;
        }
        for (lane, index) in [-1, 0, 1].into_iter().zip(lanes) {
            let b = &mut self.infantry[index];
            b.reset_route();
            b.flank = None;
            b.snap.objective = C;
            b.detour = Some(Detour {
                objective: C,
                leg: Leg::Climb,
                deadline: self.ai_tick_counter + 30 * 60,
                reinforcement_lane: Some(lane),
            });
        }
    }

    pub(in crate::sim) fn advance_patrol(&mut self) {
        let mut waiting = 0;
        let mut depart = u64::MAX;
        let mut travelling = 0;
        let active = self.scripted_objective.is_none()
            && !self.multiplayer_managed
            && self.outcome == MatchOutcome::InProgress;
        for b in &mut self.infantry {
            let Some(plan) = b.detour else { continue };
            if !active
                || b.snap.objective != plan.objective
                || b.scatter.is_some()
                || (plan.running() && self.ai_tick_counter >= plan.deadline)
            {
                b.reset_route();
                b.detour = None;
                continue;
            }
            if matches!(plan.leg, Leg::Climb | Leg::Gather(_)) {
                travelling += 1;
            }
            if !b.snap.alive
                || !plan.running()
                || b.snap.position.distance_squared(plan.post(b)) > 0.65 * 0.65
            {
                continue;
            }
            let leg = match plan.leg {
                Leg::Climb => Leg::Gather(self.ai_tick_counter + 8 * 60),
                Leg::Traverse => Leg::Approach,
                Leg::Gather(t) => {
                    waiting += 1;
                    depart = depart.min(t);
                    continue;
                }
                Leg::Approach => Leg::Guard,
                Leg::Guard => continue,
            };
            b.reset_route();
            b.detour = Some(Detour { leg, ..plan });
        }
        if waiting > 0 && (waiting >= travelling || self.ai_tick_counter >= depart) {
            for b in &mut self.infantry {
                if let Some(plan) = b.detour
                    && matches!(plan.leg, Leg::Gather(_))
                {
                    b.reset_route();
                    b.detour = Some(Detour {
                        leg: Leg::Traverse,
                        ..plan
                    });
                }
            }
        }
    }
}
