//! Reserve distinct approaches to the objective before the column arrives.
use super::*;

#[cfg(test)]
mod tests;

pub(super) fn anchor(bot: &InfantryRuntime, zone: &CaptureZoneState) -> Option<Vec3> {
    let row = bot.squad_id()? as f32;
    let lane = 2. - (bot.formation_slot? % 5) as f32;
    let (side, rank) = match bot.snap.faction {
        Faction::OrbitalCrown => (1., row),
        Faction::ContinentalMilitia => (-1., 3. - row),
    };
    let (depth, lateral) = match zone.id {
        // Keep the assault routes. Stagger defenders across the bridge deck.
        CapturePointId::A if side > 0. => return None,
        CapturePointId::A => (1. + rank * 2., lane * 1.8 + (rank - 1.5) * 0.445),
        CapturePointId::B => return None,
        CapturePointId::C if side < 0. => return None,
        // The outer file clears the wing. The next covers its inside
        // edge. Split the centre file either side of the parked Frames.
        CapturePointId::C if lane.abs() == 2. => {
            (6. + rank * 1.55, lane.signum() * (14.6 - rank * 0.55))
        }
        CapturePointId::C if lane != 0. => (10. + rank * 1.55, lane * (9. - rank * 0.60)),
        CapturePointId::C => (11. + rank * 1.45, if rank % 2. == 0. { 4. } else { -4. }),
    };
    let offset = Vec3::new(side * depth, 0., lateral);
    (offset.length() + RADIUS < zone.radius).then_some(zone.position + offset)
}

// Check a pair of approach lanes per file. Nearby soldiers watch the same
// entrance from different positions. Alternate ranks check the outer lane
// first. If both are screened, look along a clear edge of the obstruction.
pub(super) fn watch(
    bot: &InfantryRuntime,
    zone: &CaptureZoneState,
    mut clear: impl FnMut(Vec3, Vec3) -> bool,
) -> Option<Vec3> {
    let slot = bot.formation_slot?;
    let forward = match bot.snap.faction {
        Faction::OrbitalCrown => Vec3::NEG_X,
        Faction::ContinentalMilitia => Vec3::X,
    };
    let from = bot.snap.position + Vec3::Y * 1.25;
    let side = if from.z >= zone.position.z {
        Vec3::Z
    } else {
        Vec3::NEG_Z
    };
    let mut widths = match zone.id {
        CapturePointId::A => [0., 3.4],
        CapturePointId::B => [3., 8.],
        CapturePointId::C => [13.5, 17.],
    };
    if (slot / 5) % 2 == 1 {
        widths.swap(0, 1);
    }
    let far = zone.position + forward * zone.radius;
    for width in widths {
        let end = (far + side * width).with_y(from.y - 0.1);
        let delta = (end - from).with_y(0.);
        if delta.dot(forward) > 0.5 * delta.length() && clear(from, end) {
            return Some(delta);
        }
    }
    for distance in [24., 8.] {
        for degrees in [0_f32, 4., -4., 20., -20., 40., -40., 55., -55.] {
            let (s, c) = degrees.to_radians().sin_cos();
            let direction = forward * c + side * s;
            if clear(from, from + distance * direction) {
                return Some(direction);
            }
        }
    }
    None
}
