//! A Spectre can trade capture presence for a brief elevated firing angle.
use super::*;
use rapier3d::parry::query::details::ShapeCastOptions;

const INTERVAL: f32 = 7.;
const DESCEND_AFTER: f32 = 1.35;
// At 18 m/s the highest angle still leaves time for a real weapon retry.
const MAX_RISE: f32 = 18.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Overwatch {
    objective: CapturePointId,
    enemy: u32,
    aim: Vec3,
    feet_y: f32,
    leaves_capture: bool,
}

impl Overwatch {
    // A different target crossed the line during the rise. The gun will
    // still be recovering when the flight ends, so abandon the old angle.
    pub(super) fn after_shot(mut self, enemy: u32, aim: Vec3) -> Option<Self> {
        self.aim = aim;
        (self.enemy == enemy).then_some(self)
    }
}

impl SectorDirector {
    pub(in crate::sim) fn recall_overwatch(&self, index: usize) -> bool {
        let bot = &self.bot_frames[index];
        bot.overwatch.is_some_and(|plan| {
            plan.objective != bot.objective
                || plan.leaves_capture && self.enemy_present(bot.objective, bot.faction)
        })
    }
}

impl HeadlessSimulation {
    // Check the full upward corridor once, including overhangs that miss
    // the centre line. Ignore a floor contact we are moving away from.
    fn lift_clearance(&self, pos: Vec3) -> f32 {
        let ft = &self.frame_tuning;
        let center = pos + Vec3::Y * (ft.capsule_half_height + ft.capsule_radius);
        let capsule = Capsule::new_y(ft.capsule_half_height, ft.capsule_radius);
        let options = ShapeCastOptions {
            stop_at_penetration: false,
            ..ShapeCastOptions::with_max_time_of_impact(MAX_RISE + 0.05)
        };
        let room = self
            .environment_query_pipeline(&DefaultQueryDispatcher)
            .cast_shape(
                &Pose::from_translation(Vector::new(center.x, center.y, center.z)),
                Vector::Y,
                &capsule,
                options,
            )
            .map_or(MAX_RISE, |(_, hit)| hit.time_of_impact - 0.05);
        room.min(self.spawn_pos.y + drive::CEILING - pos.y)
    }

    fn clear_overwatch_angle(&self, i: usize, feet: Vec3, target: FireTarget) -> bool {
        let enemy = &self.frames[target.index];
        if feet.distance_squared(enemy.position) > RANGE * RANGE {
            return false;
        }
        // The wrist converges on this line as the aiming arm tracks down.
        // The volley still needs a fresh trace from the actual wrist.
        let offset = feet - target.core;
        let yaw = offset.x.atan2(offset.z);
        let shoulder = FrameRigDimensions::for_kind(self.frames[i].kind).right_shoulder;
        let start = feet + Quat::from_rotation_y(yaw) * shoulder;
        let delta = target.core - start;
        let Some(dir) = delta.try_normalize() else {
            return false;
        };
        let (_, hit) =
            self.raycast_combat_targets(start, dir, delta.length(), Some(self.frames[i].id));
        matches!(hit, Some(CombatHitTarget::FrameLimb { frame_id, .. }) if frame_id == enemy.id)
    }

    pub(super) fn consider_overwatch(&mut self, index: usize, i: usize, targets: &[FireTarget]) {
        let d = self.skirmish.as_ref().unwrap();
        let bot = &d.bot_frames[index];
        let frame = self.frames[i];
        let pos = frame.position;
        if let Some(mut plan) = bot.overwatch {
            // Recheck the promised angle at the normal retry cadence. Stop
            // chasing it if the target disappears, moves out of range or hides.
            let updated = targets
                .iter()
                .copied()
                .find(|t| self.frames[t.index].id == plan.enemy)
                .filter(|t| self.clear_overwatch_angle(i, pos.with_y(plan.feet_y), *t))
                .map(|t| {
                    plan.aim = t.core;
                    plan
                });
            self.skirmish.as_mut().unwrap().bot_frames[index].overwatch = updated;
            return;
        }
        if targets.is_empty()
            || !frame.grounded
            || frame.hop_cooldown > 0.
            || bot.evasion.committed()
            || bot.escort.active()
            || bot.coordination.busy()
            || !d
                .frame_post(index)
                .is_some_and(|(post, stop)| (post - pos).with_y(0.).length() <= stop)
            || self.ground_below(pos + Vec3::Y, 2.).is_none()
        {
            return;
        }
        let Some(zone) = d.zones.iter().find(|z| z.id == bot.objective) else {
            return;
        };
        let defending = zone.contains(pos) && zone.within_capture_height(pos);
        let contested = d.enemy_present(zone.id, bot.faction);
        let room = self.lift_clearance(pos);
        // Include the remaining capture budget on sloping ground.
        let low = (zone.capture_ceiling() - 0.25 - pos.y).clamp(4., MAX_RISE);
        let mut rises = [4., low, 7.75, 10., 14., MAX_RISE];
        rises.sort_unstable_by(f32::total_cmp);
        let mut previous = 0.;
        for rise in rises {
            if rise - previous < 0.01 {
                continue;
            }
            previous = rise;
            let feet = pos + Vec3::Y * rise;
            let leaves_capture = defending && !zone.within_capture_height(feet);
            if rise > room || leaves_capture && contested {
                break;
            }
            let Some(target) = targets
                .iter()
                .copied()
                .find(|t| self.clear_overwatch_angle(i, feet, *t))
            else {
                continue;
            };
            let plan = Overwatch {
                objective: zone.id,
                enemy: self.frames[target.index].id,
                aim: target.core,
                feet_y: feet.y,
                leaves_capture,
            };
            self.skirmish.as_mut().unwrap().bot_frames[index].overwatch = Some(plan);
            let frame = &mut self.frames[i];
            frame.update_lift(
                PilotInput {
                    jump: true,
                    ..Default::default()
                },
                FIXED_DT,
            );
            frame.hop_cooldown = INTERVAL;
            frame.ground_boost = false;
            break;
        }
    }

    pub(super) fn step_overwatch(
        &mut self,
        index: usize,
        bot: &mut BotFrameState,
        on_post: bool,
        dt: f32,
    ) {
        let mut frame = self.frames[index];
        let pos = frame.position;
        if !on_post
            || self.frame_combats[index].primary_weapon.is_none()
            || self.frame_combats[index].limb(LimbSocket::RightArm).severed
            || self.ground_below(pos + Vec3::Y, MAX_RISE + 2.).is_none()
            || frame.hop_cooldown <= INTERVAL - DESCEND_AFTER
        {
            bot.overwatch = None;
        }
        let room = bot
            .overwatch
            .map_or(0., |plan| (plan.feet_y - pos.y).max(0.));
        let lift = PilotInput {
            jump: room > 0.01,
            crouch: bot.overwatch.is_none(),
            ..Default::default()
        };
        if frame.grounded && lift.jump {
            frame.velocity.y = self.frame_variants.spec(frame.kind).hop_velocity;
        } else {
            frame.update_lift(lift, dt);
        }
        self.fly_spectre(&mut frame, lift, dt);
        // The shared sweep applies gravity, so supply the compensating thrust.
        frame.velocity.y = frame.velocity.y.min(room / dt) + self.frame_tuning.gravity * dt;
        self.sweep_frame(&mut frame, Vec3::ZERO, dt);
        if frame.grounded || frame.position.y <= pos.y && lift.jump {
            bot.overwatch = None;
            frame.reset_drive();
            frame.velocity.y = 0.;
        }
        self.frames[index] = frame;
        self.frame_combats[index].position = frame.position;
        if let Some(plan) = bot.overwatch {
            self.aim_bot_at(index, plan.aim, dt);
        } else {
            self.set_frame_aim_yaw(frame.id, frame.yaw);
        }
    }
}
