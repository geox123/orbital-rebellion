//! Independent comparison of Infantry capsules and the grounded shin boxes
//! used for rifle fire. Animated feet can extend beyond these bounds.
use orbital_rebellion_engine::{Faction, HeadlessSimulation, InfantryBotSnapshot};
use std::{collections::BTreeMap, fmt};

#[derive(Default)]
pub(super) struct Clearance {
    overlaps: usize,
    inside: usize,
    opening: usize,
    stationary: usize,
    longest: usize,
    runs: BTreeMap<(u32, u32), (usize, usize)>,
}

impl Clearance {
    pub(super) fn observe(
        &mut self,
        sim: &HeadlessSimulation,
        soldiers: &[InfantryBotSnapshot],
        team: Faction,
        tick: usize,
    ) {
        let bots = sim.bot_frames_snapshot();
        for f in sim.frames() {
            let faction = bots
                .iter()
                .find(|b| b.0 == f.id)
                .map_or(f.kind.faction(), |b| b.1);
            if team != faction || !f.grounded || sim.frame_combat_snapshot(f.id).unwrap().downed {
                continue;
            }
            let (s, c) = f.yaw.sin_cos();
            let offset = if f.kind.faction() == Faction::OrbitalCrown {
                0.74
            } else {
                0.95
            };
            for b in soldiers.iter().filter(|b| b.alive && b.faction == team) {
                let p = b.position - f.position;
                // Rotate the soldier into Frame space. The axis of a 1.8 m
                // capsule runs from 0.4 to 1.4 m above the soldier's feet.
                let x = c * p.x - s * p.z;
                let z = s * p.x + c * p.z;
                let dx = ((x.abs() - offset).abs() - 0.38).max(0.);
                let dz = (z.abs() - 0.45).max(0.);
                let dy = (p.y + 0.4 - 3.2).max(-p.y - 1.4).max(0.);
                let gap = (dx * dx + dy * dy + dz * dz).sqrt();
                if gap >= 0.4 {
                    continue;
                }
                self.overlaps += 1;
                self.inside += usize::from(gap == 0.);
                self.opening += usize::from(tick <= 540);
                self.stationary += usize::from(f.velocity.length() < 0.09);
                let (end, run) = self.runs.entry((f.id, b.id)).or_default();
                *run = if tick == *end + 1 { *run + 1 } else { 1 };
                *end = tick;
                self.longest = self.longest.max(*run);
            }
        }
    }
}

impl fmt::Display for Clearance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Frame and rifleman contacts {} | axis inside {} | first 9 s {} | stationary {} | longest {} ticks",
            self.overlaps, self.inside, self.opening, self.stationary, self.longest
        )
    }
}
