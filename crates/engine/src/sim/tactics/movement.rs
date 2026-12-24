//! Solo Frame movement on the current clear segment of a ground route.
use super::*;

const GUARD_SECONDS: f32 = 0.5;
const RAMP_SECONDS: f32 = 0.22;

impl HeadlessSimulation {
    // A confirmed exchange starts the weapon recovery timer. Leave the
    // second part of recovery exposed even if the opponent remains in sight.
    pub(in crate::sim) fn update_bot_guard(&mut self, index: usize, recovery: f32) {
        if self.frame_combats[index].shield_raised
            && recovery <= BOT_FRAME_FIRE_INTERVAL_SEC - GUARD_SECONDS
        {
            let frame = self.frames[index];
            self.set_frame_shield_raised(frame.id, false);
            self.set_frame_aim_yaw(frame.id, frame.yaw);
        }
    }

    pub(in crate::sim) fn advance_tactical_frame(
        &mut self,
        index: usize,
        bot: &mut BotFrameState,
        goal: Vec3,
        standoff: f32,
        dt: f32,
    ) {
        let frame = &mut self.frames[index];
        frame.tick_dash(dt);
        frame.hop_cooldown = (frame.hop_cooldown - dt).max(0.);
        if self.step_bot_melee(index, bot, dt) || self.step_evasion(index, bot, goal, dt) {
            bot.escort = Escort::default();
            return;
        }
        let path = &mut bot.path;
        let frame = self.frames[index];
        if frame.kind == FrameModelKind::Spectre && frame.lift_hold > 0. {
            let on_post = (frame.position - goal).with_y(0.).length() <= standoff;
            self.step_overwatch(index, bot, on_post, dt);
            return;
        }
        let spec = self.frame_variants.spec(frame.kind);
        let walk = spec.walk_speed * frame.mobility.walk;
        let boost = spec.dash_speed * frame.mobility.dash;
        let guarding = raised_shield(&self.frame_combats[index]);
        let pos = frame.position;
        // Let the shared follower pop reached corners and cap the last step.
        let mut step = routing::follow(path, pos, goal, standoff, boost.max(walk), dt);
        let mut speed = walk;
        if frame.grounded
            && let Some(dir) = step.try_normalize()
            && let Some(&corner) = path.last()
        {
            let previous = frame.velocity.with_y(0.);
            let segment = (corner - pos).with_y(0.).length();
            let to_post = (goal - pos).with_y(0.).length() - standoff;
            let mut clear = segment.min(to_post);
            if let Some((room, slip)) = self.traffic_ahead(index, dir) {
                clear = clear.min(room);
                if room < 2. {
                    step = (dir * room.max(0.5) + slip).normalize() * step.length();
                }
            }
            // Start only on a long straight. Continue braking into a short
            // segment without pulsing the thrusters at each waypoint.
            let ramp = RAMP_SECONDS * boost;
            let aligned = previous.dot(dir) > 0.9 * previous.length();
            if !guarding && boost > walk && aligned && (frame.ground_boost || clear > 2. * ramp) {
                let throttle = ((clear - 2.) / ramp).clamp(0., 1.);
                let limit = walk + (boost - walk) * throttle;
                let accelerating = previous.dot(dir) + (boost - walk) * dt / RAMP_SECONDS;
                speed = accelerating.clamp(walk, limit);
            }
        }

        if bot.escort.active() {
            speed = speed.min(bot.escort.speed());
        }
        self.advance_autonomous_frame(index, step.clamp_length_max(speed), dt);
        let moved = &mut self.frames[index];
        moved.ground_boost =
            speed > walk && moved.grounded && moved.velocity.with_y(0.).length() > walk + 0.05;
        if let Some(aim) = bot.coordination.aim() {
            self.aim_bot_at(index, aim, dt);
        } else if guarding {
            // Lead the escort along the route. Otherwise cover the firing lane.
            let yaw = if bot.escort.active() {
                bot.escort.facing(frame.kind, moved.position - pos, dt)
            } else {
                frame.yaw
            };
            self.set_frame_aim_yaw(frame.id, yaw);
        }
    }

    // Let nearby Frames pass on opposite sides. The normal capsule sweep
    // still decides whether the sidestep is possible against the terrain.
    fn traffic_ahead(&self, index: usize, dir: Vec3) -> Option<(f32, Vec3)> {
        let pos = self.frames[index].position;
        let ft = &self.frame_tuning;
        let gap = 2. * ft.capsule_radius + 0.5;
        let height = 2. * (ft.capsule_half_height + ft.capsule_radius);
        let right = Vec3::new(-dir.z, 0., dir.x);
        let mut nearest = None;
        for (other, combat) in self.frames.iter().zip(&self.frame_combats) {
            if other.id == self.frames[index].id
                || combat.downed
                || (other.position.y - pos.y).abs() >= height
            {
                continue;
            }
            let delta = (other.position - pos).with_y(0.);
            let forward = delta.dot(dir);
            let lateral = delta.dot(right);
            let room = forward - gap;
            if forward > 0. && lateral.abs() < gap && nearest.is_none_or(|(d, _)| room < d) {
                let side = if lateral > 0. { -right } else { right };
                nearest = Some((room, side * (gap - lateral.abs())));
            }
        }
        nearest
    }
}
