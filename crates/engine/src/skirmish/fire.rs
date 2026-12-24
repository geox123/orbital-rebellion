//! Single-player Infantry volleys. The multiplayer host runs its own targeting.
use super::{
    CaptureZoneState, FiringPost, INFANTRY_FIRE_RANGE, InfantryRuntime, InfantryTracer,
    SectorDirector,
};
use crate::combat::ray_aabb_toi;
use glam::Vec3;

const FIRE_INTERVAL: f32 = 0.85;
const RETRY_INTERVAL: f32 = 0.15;
const DAMAGE: f32 = 9.0;
const POST_TICKS: u64 = 2 * 60;

// Nearby members of the same squad rank threats from a common position.
// A soldier cut off from the formation fights from their own position.
fn squad_center(infantry: &[InfantryRuntime], shooter: &InfantryRuntime) -> Vec3 {
    let Some(squad) = shooter.squad_id() else {
        return shooter.snap.position;
    };
    let mut sum = Vec3::ZERO;
    let mut count = 0;
    for member in infantry {
        if member.snap.alive
            && member.snap.faction == shooter.snap.faction
            && member.squad_id() == Some(squad)
            && member.snap.position.distance_squared(shooter.snap.position) <= 20.0 * 20.0
        {
            sum += member.snap.position;
            count += 1;
        }
    }
    // The shooter is always a live member.
    sum / count as f32
}

fn blocked(
    infantry: &[InfantryRuntime],
    shooter: usize,
    target: usize,
    start: Vec3,
    end: Vec3,
) -> bool {
    // Match the Infantry bounds in HeadlessSimulation::raycast_combat_targets.
    // A unit time of impact is the end of this segment, regardless of length.
    infantry.iter().enumerate().any(|(idx, other)| {
        if idx == shooter || idx == target || !other.snap.alive {
            return false;
        }
        let min = other.snap.position + Vec3::new(-0.42, 0.0, -0.42);
        let max = other.snap.position + Vec3::new(0.42, 1.80, 0.42);
        ray_aabb_toi(start, end - start, min, max, 1.0).is_some()
    })
}

// One rifle at a time can leave its assigned place. A nearby squadmate
// must actually see the enemy before the shooter tries to flank cover.
fn firing_position(
    infantry: &[InfantryRuntime],
    idx: usize,
    target: usize,
    zone: &CaptureZoneState,
    clear: &impl Fn(Vec3, Vec3) -> bool,
) -> Option<Vec3> {
    let shooter = &infantry[idx];
    let origin = shooter.snap.position;
    let squad = shooter.squad_id()?;
    let member = |other: &InfantryRuntime| {
        other.snap.alive
            && other.snap.faction == shooter.snap.faction
            && other.squad_id() == Some(squad)
    };
    if !zone.contains(origin)
        || shooter
            .path
            .first()
            .is_some_and(|p| (*p - origin).with_y(0.).length_squared() > 0.2 * 0.2)
        || infantry
            .iter()
            .any(|b| member(b) && b.firing_post.is_some())
    {
        return None;
    }

    let enemy = infantry[target].snap.position;
    let end = enemy + Vec3::Y * 1.15;
    let muzzle = |feet| feet + Vec3::Y * 1.25;
    if !infantry.iter().enumerate().any(|(i, spotter)| {
        let feet = spotter.snap.position;
        i != idx
            && member(spotter)
            && spotter.scatter.is_none()
            && feet.distance_squared(origin) <= 20. * 20.
            && feet.distance_squared(enemy) <= INFANTRY_FIRE_RANGE * INFANTRY_FIRE_RANGE
            && !blocked(infantry, i, target, muzzle(feet), end)
            && clear(muzzle(feet), end)
    }) {
        return None;
    }

    let side = (enemy - origin).cross(Vec3::Y).try_normalize()?;
    let side = if shooter.snap.id.is_multiple_of(2) {
        side
    } else {
        -side
    };
    // Prefer the shortest step. Keep both the crossing and the final shot
    // free of other soldiers, and reserve the destination across squads.
    [1.2, -1.2, 2.4, -2.4].into_iter().find_map(|step| {
        let post = origin + side * step;
        (zone.contains(post)
            && post.distance_squared(enemy) <= INFANTRY_FIRE_RANGE * INFANTRY_FIRE_RANGE
            && !infantry.iter().any(|other| {
                other.snap.alive
                    && (other.snap.position.distance_squared(post) < 1.
                        || other
                            .firing_post
                            .is_some_and(|p| p.position.distance_squared(post) < 1.))
            })
            && !blocked(infantry, idx, idx, muzzle(origin), muzzle(post))
            && !blocked(infantry, idx, target, muzzle(post), end)
            && clear(muzzle(origin), muzzle(post))
            && clear(muzzle(post), end))
        .then_some(post)
    })
}

// A nearby squadmate's last shot can cue the presentation while a body
// blocks the shooter's lane. This point never participates in targeting.
fn last_report(infantry: &[InfantryRuntime], shooter: &InfantryRuntime, tick: u64) -> Option<Vec3> {
    let row = shooter.squad_id()?;
    infantry
        .iter()
        .filter(|b| {
            b.snap.alive
                && b.snap.faction == shooter.snap.faction
                && b.snap.id != shooter.snap.id
                && b.squad_id() == Some(row)
                && b.snap.position.distance_squared(shooter.snap.position) <= 16. * 16.
        })
        .filter_map(|b| b.rifle_contact)
        .filter(|c| {
            tick.saturating_sub(c.tick) <= 54
                && c.victim.distance_squared(shooter.snap.position)
                    <= (INFANTRY_FIRE_RANGE + 3.).powi(2)
        })
        .max_by_key(|c| c.tick)
        .map(|c| c.victim)
}

pub(super) fn volley(
    director: &mut SectorDirector,
    ready: Vec<usize>,
    clear: impl Fn(Vec3, Vec3) -> bool,
) -> Vec<InfantryTracer> {
    let mut tracers = Vec::new();
    let mut hits = Vec::new();
    let mut candidates = Vec::new();
    let mut approaching = Vec::new();
    // In a free skirmish the Pilot's command focuses rifles on the capture
    // radius. Scripted reinforcements keep their encounter's original timing.
    let objective = director.zones.iter().find(|zone| {
        director.squad_ordered
            && director.scripted_objective.is_none()
            && zone.id == director.ordered_objective
    });
    let infantry = &mut director.infantry;
    for idx in ready {
        let shooter = &infantry[idx];
        let origin = shooter.snap.position;
        let center = squad_center(infantry, shooter);
        let focus = objective.filter(|_| {
            shooter.snap.faction == director.config.pilot_faction && shooter.squad_id().is_some()
        });
        candidates.clear();
        approaching.clear();
        for (target, enemy) in infantry.iter().enumerate() {
            if !enemy.snap.alive || enemy.snap.faction == shooter.snap.faction {
                continue;
            }
            let distance_sq = enemy.snap.position.distance_squared(origin);
            if distance_sq <= INFANTRY_FIRE_RANGE * INFANTRY_FIRE_RANGE {
                let outside = focus.is_some_and(|zone| !zone.contains(enemy.snap.position));
                candidates.push((
                    target,
                    outside,
                    enemy.snap.position.distance_squared(center),
                ));
            } else if distance_sq <= (INFANTRY_FIRE_RANGE + 3.).powi(2) {
                approaching.push((distance_sq, target));
            }
        }
        candidates
            .sort_unstable_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)).then(a.0.cmp(&b.0)));

        let start = origin + Vec3::Y * 1.25;
        let shot = candidates.iter().find_map(|&(target, _, _)| {
            let end = infantry[target].snap.position + Vec3::Y * 1.15;
            (!blocked(infantry, idx, target, start, end) && clear(start, end))
                .then_some((target, end))
        });
        let Some((target, end)) = shot else {
            // A failed firing check leaves a short interval to shoulder
            // the rifle before a visible opponent enters weapon range.
            let sight = approaching
                .iter()
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .and_then(|&(_, target)| {
                    let end = infantry[target].snap.position + Vec3::Y * 1.15;
                    (!blocked(infantry, idx, target, start, end) && clear(start, end))
                        .then_some(end)
                });
            let sight = sight
                .or_else(|| last_report(infantry, shooter, director.ai_tick_counter))
                .or_else(|| {
                    if !shooter.flank.is_some_and(|p| p.checking_corner()) {
                        return None;
                    }
                    // Raise toward the point being checked even before a
                    // specific target comes into view around the wall.
                    director
                        .zones
                        .iter()
                        .find(|z| z.id == shooter.snap.objective)
                        .map(|z| z.position + Vec3::Y * 1.15)
                });
            let shooter = &mut infantry[idx];
            shooter.snap.rifle_sight = sight;
            shooter.holding_aim = false;
            // A guard stepping out for a single covering shot can retry
            // an obstructed lane on its next staggered volley slot.
            shooter.fire_cooldown = if shooter.flank.is_some_and(|p| p.covering()) {
                0.
            } else {
                RETRY_INTERVAL
            };
            // A crossing teammate often clears the lane before the next retry.
            if director.scripted_objective.is_some()
                || shooter.formation_slot.is_none()
                || shooter.firing_post.is_some()
                || shooter.flank.is_some()
                || shooter.detour.is_some()
                || candidates.is_empty()
            {
                shooter.blocked_volleys = 0;
                continue;
            }
            shooter.blocked_volleys += 1;
            if shooter.blocked_volleys < 3 {
                continue;
            }
            shooter.blocked_volleys = 0;
            let target = candidates[0].0;
            let Some(zone) = director
                .zones
                .iter()
                .find(|z| z.id == shooter.snap.objective)
            else {
                continue;
            };
            if let Some(position) = firing_position(infantry, idx, target, zone, &clear) {
                let shooter = &mut infantry[idx];
                shooter.reset_route();
                shooter.firing_post = Some(FiringPost {
                    position,
                    target,
                    until: director.ai_tick_counter + POST_TICKS,
                });
            }
            continue;
        };
        let objective = infantry[target].snap.objective;
        let shooter = &mut infantry[idx];
        shooter.snap.rifle_sight = None;
        shooter.rifle_contact = Some(super::RifleContact {
            tick: director.ai_tick_counter,
            muzzle: start,
            victim: end,
            objective,
        });
        shooter.blocked_volleys = 0;
        if let Some(post) = &mut shooter.firing_post {
            post.target = target;
            post.until = director.ai_tick_counter + POST_TICKS;
        }
        shooter.holding_aim = true;
        shooter.fire_cooldown = FIRE_INTERVAL;
        let aim = end - start;
        shooter.snap.yaw = (-aim.x).atan2(-aim.z);
        hits.push(target);
        tracers.push(InfantryTracer {
            start,
            end,
            faction: shooter.snap.faction,
        });
    }

    // Both sides get their shot even if the opening round is lethal.
    for target in hits {
        director.damage_infantry(target, DAMAGE);
    }
    tracers
}

#[cfg(test)]
mod tests;
