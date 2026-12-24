//! Short ground routes around live Sector geometry. The swept controller decides
//! actual movement, including steps, slopes and contact with angled surfaces.

use glam::{Vec2, Vec3, Vec3Swizzles};
use rapier3d::parry::query::DefaultQueryDispatcher;
use rapier3d::prelude::{Aabb, Capsule, Pose, Vector};

use super::{BOT_FRAME_REPATH_SEC, FrameSnapshot, HeadlessSimulation};

#[cfg(test)]
mod tests;

pub(super) const FRAME_STEP: f32 = 0.65;

#[derive(Default)]
pub(super) struct Obstacles(Vec<Aabb>);

#[derive(Default)]
pub(super) struct FrameRoute {
    pub goal: Vec3,
    pub path: Vec<Vec3>,
    pub timer: f32,
    pub tick: u64,
}

impl HeadlessSimulation {
    pub(super) fn rebuild_obstacles(&mut self) {
        self.obstacles.0.clear();
        for &handle in &self.static_colliders {
            let Some(collider) = self.physics.colliders.get(handle) else {
                continue;
            };
            // The open valley terrain is one large, gently sloping triangle mesh.
            // Retain meshes with vertical faces such as the Courtyard well.
            if collider.shape().as_trimesh().is_some_and(|mesh| {
                mesh.triangles().all(|t| {
                    let n = (t.b - t.a).cross(t.c - t.a);
                    n.y.abs() >= n.length() * 0.7
                })
            }) {
                continue;
            }
            self.obstacles.0.push(collider.compute_aabb());
        }
        self.autonomous_routes.clear();
        self.knox.clear_nav_state();
        if let Some(director) = &mut self.skirmish {
            for bot in &mut director.bot_frames {
                bot.path.clear();
                bot.path_timer = 0.0;
            }
            for bot in &mut director.infantry {
                bot.reset_route();
            }
        }
    }

    pub(super) fn frame_path(&self, pos: Vec3, goal: Vec3) -> Vec<Vec3> {
        let ft = &self.frame_tuning;
        let mut path = self.obstacles.path(
            pos,
            goal,
            ft.capsule_radius,
            2.0 * (ft.capsule_half_height + ft.capsule_radius),
            FRAME_STEP,
        );
        if path.is_empty()
            && let Some(nav) = &self.nav_maps
        {
            path = nav.frame.find_path(pos, goal).unwrap_or_default();
        }
        path.reverse();
        path
    }

    pub(super) fn partner_motion(
        &mut self,
        frame: FrameSnapshot,
        goal: Vec3,
        standoff: f32,
        dt: f32,
        speed: f32,
    ) -> Vec3 {
        let mut route = self.autonomous_routes.remove(&frame.id).unwrap_or_default();
        route.timer -= dt;
        if route.timer <= 0.0
            || route.goal.distance_squared(goal) > 1.0
            || route.tick + 1 < self.tick
        {
            route.path = self.frame_path(frame.position, goal);
            route.timer = BOT_FRAME_REPATH_SEC;
            route.goal = goal;
        }
        route.tick = self.tick;
        let motion = follow(&mut route.path, frame.position, goal, standoff, speed, dt);
        self.autonomous_routes.insert(frame.id, route);
        motion
    }

    pub(super) fn sweep_frame(&self, frame: &mut FrameSnapshot, velocity: Vec3, dt: f32) {
        let ft = &self.frame_tuning;
        let feet = frame.position;
        let center = feet + Vec3::Y * (ft.capsule_half_height + ft.capsule_radius);
        let capsule = Capsule::new_y(ft.capsule_half_height, ft.capsule_radius);
        let pose = Pose::from_translation(Vector::new(center.x, center.y, center.z));
        let vertical = frame.velocity.y - ft.gravity * dt;
        let desired = Vector::new(velocity.x, vertical, velocity.z) * dt;
        let dispatcher = DefaultQueryDispatcher;
        let queries = self.query_pipeline(&dispatcher);
        let moved =
            self.frame_controller
                .move_shape(dt, &queries, &capsule, &pose, desired, |_| {});
        let delta = moved.translation;
        frame.position += Vec3::new(delta.x, delta.y, delta.z);
        frame.grounded = moved.grounded;
        frame.velocity = Vec3::new(
            delta.x / dt,
            if moved.grounded { 0.0 } else { vertical },
            delta.z / dt,
        );
    }

    pub(super) fn advance_autonomous_frame(&mut self, index: usize, motion: Vec3, dt: f32) {
        let mut frame = self.frames[index];
        self.sweep_frame(&mut frame, motion, dt);
        if motion.length_squared() > 1e-4 {
            frame.yaw = (-motion.x).atan2(-motion.z);
        }
        self.frames[index] = frame;
        self.frame_combats[index].position = frame.position;
        self.frame_combats[index].yaw = frame.yaw;
    }
}

pub(super) fn follow(
    path: &mut Vec<Vec3>,
    pos: Vec3,
    goal: Vec3,
    standoff: f32,
    speed: f32,
    dt: f32,
) -> Vec3 {
    if pos.xz().distance(goal.xz()) > standoff {
        while let Some(&waypoint) = path.last() {
            let delta = (waypoint - pos).with_y(0.0);
            if delta.length() > 0.06 {
                return delta.clamp_length_max(speed * dt) / dt;
            }
            path.pop();
        }
    }
    Vec3::ZERO
}

#[derive(Clone, Copy)]
struct Footprint {
    min: Vec2,
    max: Vec2,
}

impl Footprint {
    // Overshoot each padded corner by more than follow()'s 6 cm tolerance.
    // A partial step at the turn must remain a valid start for the next path.
    fn turn_margin(self) -> Self {
        Self {
            min: self.min - Vec2::splat(0.08),
            max: self.max + Vec2::splat(0.08),
        }
    }

    fn contains(self, p: Vec2) -> bool {
        p.cmpgt(self.min).all() && p.cmplt(self.max).all()
    }

    // Clip the segment to each axis. A tangent may run along a padded edge.
    fn blocks(self, from: Vec2, to: Vec2) -> bool {
        let mut enter = 0.0f32;
        let mut leave = 1.0f32;
        for i in 0..2 {
            let d = to[i] - from[i];
            if d.abs() < 1e-6 {
                if from[i] <= self.min[i] || from[i] >= self.max[i] {
                    return false;
                }
            } else {
                let a = (self.min[i] - from[i]) / d;
                let b = (self.max[i] - from[i]) / d;
                enter = enter.max(a.min(b));
                leave = leave.min(a.max(b));
            }
        }
        enter < leave
    }

    fn sides(self, point: Vec2) -> [Vec2; 4] {
        let p = point.clamp(self.min, self.max);
        [
            Vec2::new(self.min.x, p.y),
            Vec2::new(self.max.x, p.y),
            Vec2::new(p.x, self.min.y),
            Vec2::new(p.x, self.max.y),
        ]
    }
}

impl Obstacles {
    /// A short visibility graph over expanded corners. Include projected edge
    /// points for buried targets such as the center of the Crashed Carrier.
    pub(super) fn path(
        &self,
        start: Vec3,
        goal: Vec3,
        radius: f32,
        height: f32,
        step: f32,
    ) -> Vec<Vec3> {
        let padding = Vec2::splat(radius + 0.08);
        let solids: Vec<_> = self
            .0
            .iter()
            .filter(|b| b.maxs.y > start.y + step && b.mins.y < start.y + height + 0.04)
            .map(|b| Footprint {
                min: Vec2::new(b.mins.x, b.mins.z) - padding,
                max: Vec2::new(b.maxs.x, b.maxs.z) + padding,
            })
            .collect();
        let origin = start.xz();
        let target = goal.xz();
        let visible = |a, b| !solids.iter().any(|s| s.blocks(a, b));
        if visible(origin, target) {
            return vec![goal];
        }
        // A previous step may have left the actor inside a corner's safety
        // margin. Steer back out before searching, without teleporting it.
        let clear = |p: &Vec2| !solids.iter().any(|s| s.contains(*p));
        if !clear(&origin) {
            return solids
                .iter()
                .filter(|s| s.contains(origin))
                .flat_map(|s| s.turn_margin().sides(origin))
                .filter(clear)
                .min_by(|a, b| {
                    a.distance_squared(origin)
                        .total_cmp(&b.distance_squared(origin))
                })
                .map(|p| vec![Vec3::new(p.x, start.y, p.y)])
                .unwrap_or_default();
        }
        let mut nodes = vec![origin];
        if clear(&target) {
            nodes.push(target);
        }
        for s in &solids {
            let s = s.turn_margin();
            nodes.extend(
                [
                    s.min,
                    s.max,
                    Vec2::new(s.min.x, s.max.y),
                    Vec2::new(s.max.x, s.min.y),
                ]
                .into_iter()
                .filter(clear),
            );
            if s.contains(target) {
                nodes.extend(s.sides(target).into_iter().filter(clear));
            }
        }

        // A* with deterministic ties. If the objective is obstructed, keep the
        // closest reachable perimeter point and break ties by travel distance.
        let mut cost = vec![f32::INFINITY; nodes.len()];
        let mut visited = vec![false; nodes.len()];
        let mut parent = vec![0; nodes.len()];
        cost[0] = 0.0;
        let remaining = |i: usize| nodes[i].distance(target);
        let estimate = |i: usize, cost: &[f32]| cost[i] + remaining(i);
        let mut best = 0;
        while let Some(i) = (0..nodes.len())
            .filter(|&i| !visited[i] && cost[i].is_finite())
            .min_by(|&a, &b| estimate(a, &cost).total_cmp(&estimate(b, &cost)))
        {
            visited[i] = true;
            if (remaining(i), cost[i]) < (remaining(best), cost[best]) {
                best = i;
            }
            if nodes[i] == target {
                break;
            }
            for j in 1..nodes.len() {
                if visited[j] {
                    continue;
                }
                let next = cost[i] + nodes[i].distance(nodes[j]);
                if next < cost[j] && visible(nodes[i], nodes[j]) {
                    cost[j] = next;
                    parent[j] = i;
                }
            }
        }
        let mut path = Vec::new();
        while best != 0 {
            path.push(Vec3::new(nodes[best].x, start.y, nodes[best].y));
            best = parent[best];
        }
        path.reverse();
        path
    }
}
