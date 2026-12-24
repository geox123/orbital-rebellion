//! A shared point on the ground distinguishes overlapping fields of fire
//! from two parallel views down opposite sides of the carrier.
use glam::{Quat, Vec3};
use orbital_rebellion_engine::{
    CaptureZoneState, Faction, HeadlessSimulation, InfantryBotSnapshot, combat::ray_aabb_toi,
    sim::CombatHitTarget, skirmish::INFANTRY_FIRE_RANGE,
};
use std::fmt;

#[derive(Default)]
pub(super) struct Coverage {
    guards: usize,
    sighted: usize,
    facing: usize,
    points: usize,
    watched: usize,
    shared: usize,
}

// Probe every 10° within 60° of the road. At 21 m the arc is outside
// even the Mill and within rifle range of the opposite edge of each zone.
fn approaches(sim: &HeadlessSimulation, side: Faction, center: Vec3) -> [Option<Vec3>; 13] {
    let forward = match side {
        Faction::ContinentalMilitia => Vec3::X,
        Faction::OrbitalCrown => Vec3::NEG_X,
    };
    std::array::from_fn(|i| {
        let yaw = (i as f32 * 10. - 60.).to_radians();
        let at = center + Quat::from_rotation_y(yaw) * forward * 21.;
        let ground = sim.ground_below(at + Vec3::Y * 0.75, 1.5)?;
        Some(at.with_y(ground + 1.15))
    })
}

fn clear(sim: &HeadlessSimulation, index: usize, from: Vec3, to: Vec3) -> bool {
    // Trace back to the guard to avoid starting inside the shooter's box.
    // Any intervening soldier obscures this particular point.
    let delta = from - to;
    let range = delta.length();
    if range > INFANTRY_FIRE_RANGE
        || !matches!(sim.raycast_combat_targets_pub(to, delta / range, range, None).1,
                    Some(CombatHitTarget::Infantry(id)) if id == index)
    {
        return false;
    }
    let pilot = sim.snapshot();
    if pilot.active_frame_id.is_none()
        && ray_aabb_toi(
            to,
            delta,
            pilot.position - Vec3::new(0.42, 0., 0.42),
            pilot.position + Vec3::new(0.42, 1.8, 0.42),
            1.,
        )
        .is_some()
    {
        return false;
    }
    // As in the solo volley, include the grounded shins below the limb boxes.
    !sim.frames().iter().any(|f| {
        if !f.grounded || sim.frame_combat_snapshot(f.id).unwrap().downed {
            return false;
        }
        let local = Quat::from_rotation_y(-f.yaw);
        let offset = match f.kind.faction() {
            Faction::OrbitalCrown => 0.74,
            Faction::ContinentalMilitia => 0.95,
        };
        let half = Vec3::new(0.38, 1.6, 0.45);
        [-offset, offset].into_iter().any(|x| {
            let center = Vec3::new(x, half.y, 0.);
            ray_aabb_toi(
                local * (to - f.position),
                local * delta,
                center - half,
                center + half,
                1.,
            )
            .is_some()
        })
    })
}

impl Coverage {
    pub(super) fn observe(
        &mut self,
        sim: &HeadlessSimulation,
        team: Faction,
        soldiers: &[InfantryBotSnapshot],
        zone: &CaptureZoneState,
    ) {
        let targets = approaches(sim, team, zone.position);
        let mut watchers = [0; 13];
        for (index, b) in soldiers.iter().enumerate() {
            if !b.alive
                || b.faction != team
                || (b.position - zone.position).with_y(0.).length() > zone.radius
            {
                continue;
            }
            self.guards += 1;
            let mut sighted = false;
            let mut facing = false;
            let muzzle = b.position + Vec3::Y * 1.25;
            let forward = Quat::from_rotation_y(b.yaw) * Vec3::NEG_Z;
            for (target, count) in targets.iter().zip(&mut watchers) {
                let Some(point) = target else { continue };
                if clear(sim, index, muzzle, *point) {
                    sighted = true;
                    // 0.1 s of an idle guard's 210°/s turn. Weapon cooldown
                    // and actual engagement are outside this measurement.
                    let dir = (*point - muzzle).with_y(0.).normalize();
                    if forward.dot(dir) >= 21_f32.to_radians().cos() {
                        facing = true;
                        *count += 1;
                    }
                }
            }
            self.sighted += usize::from(sighted);
            self.facing += usize::from(facing);
        }
        // Include arrivals with no defenders to expose any capture delay.
        self.points += targets.iter().flatten().count();
        self.watched += watchers.iter().filter(|&&n| n >= 1).count();
        self.shared += watchers.iter().filter(|&&n| n >= 2).count();
    }
}

impl fmt::Display for Coverage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "coverage guards {} | clear to arc {} | facing within 21 deg {} | point samples {} | watched {} | watched by two or more {}",
            self.guards, self.sighted, self.facing, self.points, self.watched, self.shared,
        )
    }
}
