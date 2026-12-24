//! Infantry use Pilot-sized clearance. Routes supply horizontal waypoints only,
//! never a height to teleport to. Every step needs footing and a clear sweep.
use super::*;
use crate::scene::CapturePointId;
use crate::skirmish::{CaptureZoneState, INFANTRY_MOVE_SPEED, InfantryRuntime};
use rapier3d::parry::query::details::ShapeCastOptions;

mod escort;
mod flank;
pub(crate) use flank::Flank;
mod guard;
mod patrol;
pub(crate) use patrol::Detour;
mod traffic;
pub(crate) use escort::Escort;
pub(super) use traffic::Traffic;

const RUN_SPEED: f32 = INFANTRY_MOVE_SPEED * 1.36;

#[cfg(test)]
mod crowd_tests;
#[cfg(test)]
mod frame_clearance_tests;
#[cfg(test)]
mod tests;

const HEIGHT: f32 = 1.8;
const RADIUS: f32 = 0.4;
// Includes the transition between the creek bank and the covered bridge deck.
const STEP: f32 = 0.60;

/// Each Concord squad keeps its spawn lanes. The front rank is the row
/// closest to the Foundry, which is numbered in opposite order at each base.
fn formation_goal(bot: &InfantryRuntime, zone: &CaptureZoneState) -> Option<Vec3> {
    let row = bot.squad_id()? as f32;
    let column = bot.formation_slot? % 5;
    let lane = 2.0 - column as f32;
    let (side, rank, rally_x) = match bot.snap.faction {
        Faction::OrbitalCrown => (1.0, row, 30.0),
        Faction::ContinentalMilitia => (-1.0, 3.0 - row, -22.0),
    };
    let (depth, lateral) = match zone.id {
        // Keep to the bridge deck and leave the walls clear.
        CapturePointId::A => (1.0 + rank * 2.0, lane * 1.7),
        // Stagger the ranks to give the rear soldiers a line of fire.
        CapturePointId::B => (4.0 + rank * 2.0, lane * 3.6 + (rank - 1.5) * 0.85),
        // The carrier hull and wings occupy the middle of the zone.
        CapturePointId::C => (11.0 + rank * 1.5, lane * 3.0),
    };
    let offset = Vec3::new(side * depth, 0.0, lateral);
    if offset.length() + RADIUS >= zone.radius {
        return None;
    }
    // Pass inside the dry-stone walls on the approach to the Foundry.
    // Once past the rally line, orders and repaths never send a squad back.
    if zone.id == CapturePointId::B
        && (bot.snap.position.x - zone.position.x - rally_x) * side > 5.0
    {
        let z = [8.8, 6.4, 0.0, -6.4, -8.8][column];
        return Some(zone.position + Vec3::new(rally_x, 0.0, z));
    }
    Some(zone.position + offset)
}

// A passing teammate need not turn the whole rank away. Stagger updates
// while holding position. The volley always checks fresh lines of fire.
pub(super) fn face_approach(
    bot: &mut InfantryRuntime,
    zone: &CaptureZoneState,
    dt: f32,
    tick: u64,
    mut clear: impl FnMut(&InfantryRuntime, Vec3, Vec3) -> bool,
) {
    if dt <= 0.
        || bot.formation_slot.is_none()
        || bot.velocity != Vec3::ZERO
        || bot.scatter.is_some()
        || bot.firing_post.is_some()
        || bot.holding_aim
        || !zone.contains(bot.snap.position)
    {
        bot.watch = None;
        return;
    }
    if bot.watch.is_none() || (tick + u64::from(bot.snap.id)).is_multiple_of(60) {
        bot.watch = Some(
            guard::watch(bot, zone, |a, b| clear(bot, a, b)).unwrap_or_else(|| {
                let approach = match bot.snap.faction {
                    Faction::ContinentalMilitia => Vec3::X,
                    Faction::OrbitalCrown => Vec3::NEG_X,
                };
                zone.position + approach * zone.radius - bot.snap.position
            }),
        );
    }
    let Some(direction) = bot.watch else { return };
    if direction.with_y(0.).length_squared() < 0.01 {
        return;
    }
    let turn = (-direction.x).atan2(-direction.z) - bot.snap.yaw;
    let limit = 210_f32.to_radians() * dt;
    bot.snap.yaw += turn.sin().atan2(turn.cos()).clamp(-limit, limit);
}

fn footing(queries: &QueryPipeline<'_>, at: Vec3) -> Option<Vec3> {
    let probe = Ray::new(
        Vector::new(at.x, at.y + STEP + 0.01, at.z),
        Vector::new(0.0, -1.0, 0.0),
    );
    let (_, hit) = queries.cast_ray_and_get_normal(&probe, 2.0 * STEP + 0.01, true)?;
    // A solid hit from inside a wall has zero time of impact. Reject steep
    // faces too, so the underside of a wreck or balcony never becomes ground.
    if hit.time_of_impact < 0.01 || hit.normal.y < std::f32::consts::FRAC_1_SQRT_2 {
        return None;
    }
    Some(at.with_y(at.y + STEP + 0.01 - hit.time_of_impact))
}

fn walk(queries: &QueryPipeline<'_>, feet: Vec3, step: Vec3) -> Option<Vec3> {
    let next = footing(queries, feet + step)?;
    // The lower section can negotiate a stair. Sweep the remaining capsule,
    // including any climb, so a thin fence or low ceiling can't be skipped.
    let body = Capsule::new_y((HEIGHT - STEP) * 0.5 - RADIUS, RADIUS);
    let center = feet + Vec3::Y * ((HEIGHT + STEP) * 0.5);
    let start = Pose::from_translation(Vector::new(center.x, center.y, center.z));
    let delta = next - feet;
    if queries
        .cast_shape(
            &start,
            Vector::new(delta.x, delta.y, delta.z),
            &body,
            ShapeCastOptions::with_max_time_of_impact(1.0),
        )
        .is_some()
    {
        return None;
    }
    Some(next)
}

impl HeadlessSimulation {
    pub(super) fn ground_infantry_spawns(&self, director: &mut SectorDirector) {
        let dispatcher = DefaultQueryDispatcher;
        let queries = self.environment_query_pipeline(&dispatcher);
        for bot in &mut director.infantry {
            if let Some(home) = footing(&queries, bot.home) {
                bot.home = home;
                bot.snap.position = home;
            }
        }
    }

    pub(super) fn advance_infantry(
        &self,
        queries: &QueryPipeline<'_>,
        bot: &mut InfantryRuntime,
        zone: &CaptureZoneState,
        dt: f32,
        formations: bool,
        traffic: &mut Traffic,
    ) {
        let start = bot.snap.position;
        if let Some(scatter) = &mut bot.scatter {
            // A disappearing bridge can leave Infantry a metre above the
            // creek. Fall to real terrain before trying to run across it.
            let probe = Ray::new(Vector::new(start.x, start.y + 0.05, start.z), Vector::NEG_Y);
            if let Some((_, toi)) = queries.cast_ray(&probe, 20., true)
                && toi > 0.06
            {
                scatter.fall_speed += self.tuning.gravity * dt;
                bot.snap.position.y -= (scatter.fall_speed * dt).min(toi - 0.05);
                return;
            }
            scatter.remaining -= dt;
            let expired = scatter.remaining <= 0.;
            let away = scatter.direction;
            let side = away.cross(Vec3::Y);
            for direction in [away, side, -side] {
                let velocity = traffic.steer(queries, bot, direction * RUN_SPEED, dt);
                if velocity == Vec3::ZERO {
                    break;
                }
                if let Some(next) = walk(queries, start, velocity * dt) {
                    bot.snap.position = next;
                    bot.snap.yaw = (-velocity.x).atan2(-velocity.z);
                    // Resume the escape heading after passing a squadmate.
                    if let Some(scatter) = &mut bot.scatter {
                        scatter.direction = direction;
                    }
                    break;
                }
            }
            if expired {
                bot.scatter = None;
                bot.reset_route();
            }
            return;
        }
        // Recover the distance lost in a shield escort or sidestep.
        let speed =
            if bot.flank.is_some_and(Flank::running) || bot.detour.is_some_and(Detour::running) {
                RUN_SPEED
            } else if formations && bot.firing_post.is_none() && dt > 0. {
                (INFANTRY_MOVE_SPEED + bot.rejoin_distance / dt).min(RUN_SPEED)
            } else {
                INFANTRY_MOVE_SPEED
            };
        let (goal, standoff) = if let Some(post) = bot.firing_post {
            // A clear firing lane can end over a ledge. Check the full
            // crossing once, then keep the same per-step sweeps as a march.
            if bot.path.is_empty() {
                if walk(queries, start, (post.position - start).with_y(0.)).is_none() {
                    bot.reset_route();
                    return;
                }
                bot.path.push(post.position);
            }
            (post.position, 0.06)
        } else if let Some(plan) = bot.flank {
            (plan.post(bot, zone), 0.12)
        } else if let Some(detour) = bot.detour {
            (detour.post(bot), 0.12)
        } else if traffic.active()
            && let Some(post) = guard::anchor(bot, zone)
        {
            (post, 0.04)
        } else if formations && let Some(goal) = formation_goal(bot, zone) {
            (goal, 0.18)
        } else {
            (zone.position, (zone.radius * 0.8).min(4.5))
        };
        let distance = (goal - start).with_y(0.0).length();
        if dt <= 0. {
            return;
        }
        // Inside a post's last few steps, make room even when the
        // route is finished. Keep the post for the return journey.
        if zone.contains(start)
            && distance <= 2.25
            // A runner already making progress uses ordinary route steering.
            && (distance<=standoff || bot.velocity.dot((goal-start).with_y(0.).normalize_or_zero())<=2.)
            && let Some(velocity) = traffic.yield_post(queries, bot, dt)
        {
            if velocity != Vec3::ZERO
                && let Some(next) = walk(queries, start, velocity * dt)
            {
                bot.snap.position = next;
                if !bot.holding_aim {
                    bot.snap.yaw = (-velocity.x).atan2(-velocity.z);
                }
            }
            return;
        }
        if bot.firing_post.is_none()
            && let Some(away) = traffic.parked_step(bot, goal, zone)
        {
            if away == Vec3::ZERO {
                return;
            }
            let velocity = traffic.steer(queries, bot, away, dt);
            if velocity != Vec3::ZERO
                && let Some(next) = walk(queries, start, velocity * dt)
            {
                bot.snap.position = next;
                bot.snap.yaw = (-velocity.x).atan2(-velocity.z);
                return;
            }
        }
        if distance <= standoff {
            return;
        }
        bot.path_timer -= dt;
        // Static geometry and fixed objectives allow reusing a clear route
        // until an order, respawn, or a failed sweep invalidates it.
        if bot.path.is_empty() {
            if bot.path_timer > 0.0 {
                return;
            }
            let mut route = self.obstacles.path(start, goal, RADIUS, HEIGHT, STEP);
            if route.is_empty()
                && let Some(nav) = self.nav_maps.as_ref()
            {
                route = nav.pilot.find_path(start, goal).unwrap_or_default();
            }
            route.reverse();
            bot.path = route;
            bot.path_timer = 1.0 + (bot.snap.id % 11) as f32 * 0.069;
        }
        traffic.round_corner(queries, bot);
        let velocity = routing::follow(&mut bot.path, start, goal, standoff, speed, dt);
        if velocity == Vec3::ZERO {
            return;
        }
        let requested = velocity;
        let velocity = traffic.steer(queries, bot, requested, dt);
        if bot.firing_post.is_none()
            && requested != velocity
            && traffic.near_moving_frame()
            && !zone.contains(start)
        {
            // Recover up to one metre of forward progress after yielding
            // to a passing Frame. Preserve any longer shield escort debt.
            let lost = (requested.length() - velocity.dot(requested.normalize())).max(0.) * dt;
            bot.rejoin_distance = (bot.rejoin_distance + lost).min(bot.rejoin_distance.max(1.));
        }
        if velocity == Vec3::ZERO {
            return;
        }
        if let Some(next) = walk(queries, start, velocity * dt) {
            if bot.rejoin_distance > 0. {
                let recovered = (velocity.length() - INFANTRY_MOVE_SPEED).max(0.) * dt;
                bot.rejoin_distance = (bot.rejoin_distance - recovered).max(0.);
            }
            bot.snap.position = next;
            // Back into cover with the weapon still pointed at the corner.
            if !bot.flank.is_some_and(Flank::withdrawing) {
                bot.snap.yaw = (-velocity.x).atan2(-velocity.z);
            }
        } else {
            // A sightline can cross a drop or a low obstruction. Give up the
            // short move on a failed step rather than detouring out of cover.
            bot.reset_route();
            bot.path_timer = 0.21 + (bot.snap.id % 7) as f32 * 0.037;
        }
    }
}
