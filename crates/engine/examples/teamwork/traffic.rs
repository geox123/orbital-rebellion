//! Measure friendly spacing without reading the controller's assignments.
use orbital_rebellion_engine::{Faction, InfantryBotSnapshot};
use std::{collections::BTreeMap, fmt};

#[derive(Default)]
pub(super) struct Traffic {
    close: usize,
    severe: usize,
    first_eight_seconds: usize,
    longest: usize,
    runs: BTreeMap<(u32, u32), (usize, usize)>,
}

impl Traffic {
    pub(super) fn observe(&mut self, soldiers: &[InfantryBotSnapshot], team: Faction, tick: usize) {
        for (i, a) in soldiers.iter().enumerate() {
            if !a.alive || a.faction != team {
                continue;
            }
            for b in &soldiers[i + 1..] {
                if !b.alive || b.faction != team {
                    continue;
                }
                let delta = a.position - b.position;
                let distance = delta.with_y(0.).length_squared();
                // Exclude different floors, count each unordered pair once.
                if delta.y.abs() > 1.5 || distance >= 0.8 * 0.8 {
                    continue;
                }
                self.close += 1;
                self.severe += usize::from(distance < 0.4 * 0.4);
                self.first_eight_seconds += usize::from(tick <= 8 * 60);
                let (last, count) = self
                    .runs
                    .entry((a.id.min(b.id), a.id.max(b.id)))
                    .or_default();
                *count = if tick == *last + 1 { *count + 1 } else { 1 };
                *last = tick;
                self.longest = self.longest.max(*count);
            }
        }
    }
}

impl fmt::Display for Traffic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "friendly pairs per tick summed over 30 s | under 0.8 m {} | first 8 s {} | under 0.4 m {} | longest run {} ticks",
            self.close, self.first_eight_seconds, self.severe, self.longest
        )
    }
}
