//! How often can a guard cover the approach from this post? Cast from
//! just outside the shooter's bounds. These are possible lanes, not shots.
use glam::Vec3;
use orbital_rebellion_engine::{
    Faction, HeadlessSimulation, InfantryBotSnapshot, sim::CombatHitTarget,
};
use std::fmt;

#[derive(Default)]
pub(super) struct Approaches {
    samples: usize,
    straight: usize,
    any: usize,
    scenery: usize,
    friendly: usize,
}

impl Approaches {
    pub(super) fn observe(
        &mut self,
        sim: &HeadlessSimulation,
        team: Faction,
        soldiers: &[InfantryBotSnapshot],
        center: Vec3,
        radius: f32,
    ) {
        let facing = if team == Faction::OrbitalCrown {
            90_f32
        } else {
            -90.
        };
        for b in soldiers {
            if !b.alive || b.faction != team || (b.position - center).with_y(0.).length() > radius {
                continue;
            }
            self.samples += 1;
            for delta in [0., -60., -40., -20., 20., 40., 60.] {
                let (s, c) = (facing + delta).to_radians().sin_cos();
                let dir = Vec3::new(-s, 0., -c);
                const OFFSET: f32 = 0.62; // Clears the corners of the rifleman's box.
                const RANGE: f32 = 24.;
                let origin = b.position + dir * OFFSET + Vec3::Y * 1.25;
                let (distance, hit) =
                    sim.raycast_combat_targets_pub(origin, dir, RANGE - OFFSET, None);
                let enemy =
                    matches!(hit,Some(CombatHitTarget::Infantry(i)) if soldiers[i].faction!=team);
                if distance >= RANGE - OFFSET || enemy {
                    self.straight += usize::from(delta == 0.);
                    self.any += 1;
                    break;
                }
                if delta == 0. && distance + OFFSET < 8. {
                    self.scenery += usize::from(hit.is_none());
                    self.friendly += usize::from(matches!(hit, Some(CombatHitTarget::Infantry(_))));
                }
            }
        }
    }
}

impl fmt::Display for Approaches {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "guard samples {} | direct 24 m {} | direct scenery under 8 m {} | direct ally under 8 m {} | any of seven {} | none {}",
            self.samples,
            self.straight,
            self.scenery,
            self.friendly,
            self.any,
            self.samples - self.any
        )
    }
}
