//! Infantry use Pilot-sized clearance. Routes supply horizontal waypoints only,
//! never a height to teleport to. Every step needs footing and a clear sweep.
use super::*;
use crate::skirmish::{CaptureZoneState, INFANTRY_MOVE_SPEED, InfantryRuntime};
use rapier3d::parry::query::details::ShapeCastOptions;

const HEIGHT: f32 = 1.8;
const RADIUS: f32 = 0.4;
// Includes the transition between the creek bank and the covered bridge deck.
const STEP: f32 = 0.60;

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
            let away = scatter.direction;
            let side = away.cross(Vec3::Y);
            for direction in [away, side, -side] {
                if let Some(next) = walk(
                    queries,
                    start,
                    direction * (INFANTRY_MOVE_SPEED * 1.36 * dt),
                ) {
                    bot.snap.position = next;
                    bot.snap.yaw = (-direction.x).atan2(-direction.z);
                    scatter.direction = direction;
                    break;
                }
            }
            if scatter.remaining <= 0. {
                bot.scatter = None;
                bot.reset_route();
            }
            return;
        }
        let distance = (zone.position - start).with_y(0.0).length();
        let standoff = (zone.radius * 0.8).min(4.5);
        if distance <= standoff || dt <= 0.0 {
            return;
        }
        bot.path_timer -= dt;
        // Static geometry and fixed objectives allow reusing a clear route
        // until an order, respawn, or a failed sweep invalidates it.
        if bot.path.is_empty() {
            if bot.path_timer > 0.0 {
                return;
            }
            let mut route = self
                .obstacles
                .path(start, zone.position, RADIUS, HEIGHT, STEP);
            if route.is_empty()
                && let Some(nav) = self.nav_maps.as_ref()
            {
                route = nav
                    .pilot
                    .find_path(start, zone.position)
                    .unwrap_or_default();
            }
            route.reverse();
            bot.path = route;
            bot.path_timer = 1.0 + (bot.snap.id % 11) as f32 * 0.069;
        }
        let velocity = routing::follow(
            &mut bot.path,
            start,
            zone.position,
            standoff,
            INFANTRY_MOVE_SPEED,
            dt,
        );
        if velocity == Vec3::ZERO {
            return;
        }
        if let Some(next) = walk(queries, start, velocity * dt) {
            bot.snap.position = next;
            bot.snap.yaw = (-velocity.x).atan2(-velocity.z);
        } else {
            bot.path.clear();
            bot.path_timer = 0.21 + (bot.snap.id % 7) as f32 * 0.037;
        }
    }
}
