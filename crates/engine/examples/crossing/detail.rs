//! Track people from the second order separately from their replacements.
use super::{clearance::Clearance, traffic::Traffic};
use orbital_rebellion_engine::{
    CaptureZoneState, FIXED_DT, Faction, HeadlessSimulation, InfantryBotSnapshot, SquadReport,
};
use std::{collections::BTreeMap, fmt};

#[derive(Default)]
struct Rifleman {
    started: bool,
    fell: bool,
    arrived: Option<usize>,
    uninterrupted: bool,
    waiting: usize,
}

impl Rifleman {
    fn sample(&mut self, tick: usize, alive: bool, inside: bool, still: bool) {
        self.fell |= !alive;
        if alive && inside && self.arrived.is_none() {
            self.arrived = Some(tick);
            self.uninterrupted = self.started && !self.fell;
        }
        self.waiting = if still && alive && !inside {
            self.waiting + 1
        } else {
            0
        };
    }
}

pub(super) struct March {
    team: Faction,
    members: BTreeMap<u32, Rifleman>,
    first_frame: Option<usize>,
    combined: Option<usize>,
    longest_wait: usize,
    damage_ticks: usize,
    replies: usize,
    contacts: Clearance,
    spacing: Traffic,
}

fn inside(s: &InfantryBotSnapshot, zone: &CaptureZoneState) -> bool {
    (s.position - zone.position).with_y(0.).length() <= zone.radius
}

impl March {
    pub(super) fn new(
        soldiers: &[InfantryBotSnapshot],
        team: Faction,
        zone: &CaptureZoneState,
    ) -> Self {
        let members = soldiers
            .iter()
            .filter(|s| s.faction == team)
            .map(|s| {
                let in_zone = s.alive && inside(s, zone);
                (
                    s.id,
                    Rifleman {
                        started: s.alive && !in_zone,
                        arrived: in_zone.then_some(0),
                        ..Default::default()
                    },
                )
            })
            .collect();
        Self {
            team,
            members,
            first_frame: None,
            combined: None,
            longest_wait: 0,
            damage_ticks: 0,
            replies: 0,
            contacts: Clearance::default(),
            spacing: Traffic::default(),
        }
    }

    pub(super) fn observe(
        &mut self,
        sim: &HeadlessSimulation,
        previous: &[InfantryBotSnapshot],
        soldiers: &[InfantryBotSnapshot],
        zone: &CaptureZoneState,
        tick: usize,
        report: &SquadReport,
    ) {
        if report.frames_in_zone > 0 {
            self.first_frame.get_or_insert(tick);
        }
        if report.frames_in_zone >= 2 && report.in_zone >= 5 {
            self.combined.get_or_insert(tick);
        }
        for (s, old) in soldiers.iter().zip(previous) {
            if s.faction != self.team {
                continue;
            }
            let member = self.members.get_mut(&s.id).unwrap();
            let step = (s.position - old.position).with_y(0.);
            member.sample(
                tick,
                s.alive,
                inside(s, zone),
                old.alive && step.length_squared() < 0.001 * 0.001,
            );
            self.longest_wait = self.longest_wait.max(member.waiting);
            // Count a fall even if the engine resets health at death.
            self.damage_ticks += usize::from(old.alive && (!s.alive || s.health < old.health));
        }
        // Sample each tracer on its creation tick. Require both a matching
        // friendly muzzle and an enemy rifleman who took damage at its end.
        // Count shots, even if two landed on the same victim on this tick.
        let bots = sim.bot_frames_snapshot();
        for t in sim
            .active_tracers()
            .iter()
            .filter(|t| t.age == FIXED_DT && t.hit_target)
        {
            if !bots.iter().any(|&(id, team, _, _)| {
                team == self.team
                    && sim
                        .frame_primary_weapon_info(id)
                        .is_some_and(|(_, muzzle, _)| {
                            muzzle.distance_squared(t.start) < 0.01 * 0.01
                        })
            }) {
                continue;
            }
            if soldiers.iter().zip(previous).any(|(b, old)| {
                let offset = t.end - b.position;
                b.faction != self.team
                    && old.alive
                    && (!b.alive || b.health < old.health)
                    && offset.x.abs() <= 0.421
                    && offset.z.abs() <= 0.421
                    && (-0.001..=1.801).contains(&offset.y)
            }) {
                self.replies += 1;
            }
        }
        self.contacts.observe(sim, soldiers, self.team, tick);
        self.spacing.observe(soldiers, self.team, tick);
    }
}

impl fmt::Display for March {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let started = self.members.values().filter(|m| m.started).count();
        let mut arrivals: Vec<_> = self.members.values().filter_map(|m| m.arrived).collect();
        arrivals.sort_unstable();
        let survivors = self.members.values().filter(|m| m.uninterrupted).count();
        let fallen = self
            .members
            .values()
            .filter(|m| m.started && m.fell)
            .count();
        let time = |tick: Option<usize>| {
            tick.map_or_else(
                || "none".to_owned(),
                |n| format!("{:.2} s", n as f32 * FIXED_DT),
            )
        };
        write!(
            f,
            "reached without respawn {survivors}/{started} | unique IDs in zone {} | starters lost at least once {fallen} | damage observations {} | longest stationary wait outside {} ticks | Frame tracers matched to injured enemy Infantry {}\nfirst Frame {} | first rifleman {} | fifth distinct rifleman {} | two Frames and five Infantry together {}\n{}\n{}",
            arrivals.len(),
            self.damage_ticks,
            self.longest_wait,
            self.replies,
            time(self.first_frame),
            time(arrivals.first().copied()),
            time(arrivals.get(4).copied()),
            time(self.combined),
            self.contacts,
            self.spacing
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replacement_cannot_claim_an_uninterrupted_crossing() {
        let mut soldier = Rifleman {
            started: true,
            ..Default::default()
        };
        soldier.sample(1, true, false, true);
        soldier.sample(2, false, false, true);
        assert_eq!(soldier.waiting, 0);
        soldier.sample(3, true, true, false);
        assert_eq!(soldier.arrived, Some(3));
        assert!(!soldier.uninterrupted);
    }

    #[test]
    fn returning_to_the_zone_keeps_the_original_arrival() {
        let mut soldier = Rifleman {
            started: true,
            ..Default::default()
        };
        soldier.sample(1, true, true, false);
        soldier.sample(2, false, true, false);
        soldier.sample(3, true, true, false);
        assert_eq!(soldier.arrived, Some(1));
        assert!(soldier.uninterrupted && soldier.fell);
    }
}
