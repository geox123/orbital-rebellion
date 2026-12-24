//! A visible draw or hammer windup, followed by a committed ground lunge.
//! The director owns the route. The strike owns movement only until recovery.
use super::*;
use crate::scene::CapturePointId;

#[cfg(test)]
mod tests;

const DRAW: f32 = 24.;
const STOW: f32 = 26.;

#[derive(Clone, Copy)]
pub(super) struct Rush {
    pose: MeleePose,
    enemy: u32,
    objective: CapturePointId,
    direction: Vec3,
    belt: bool,
    age: f32,
    contact: bool,
}

impl Rush {
    fn impact_tick(self) -> f32 {
        let (rise, drive, _) = self.pose.kind.timing();
        if self.belt { DRAW + rise + drive } else { 30. }
    }

    fn recovered(self) -> f32 {
        self.impact_tick() + self.pose.kind.timing().2
    }

    fn advance(&mut self, dt: f32) {
        let (_, drive, recovery) = self.pose.kind.timing();
        let rise = if self.belt { DRAW } else { 0. };
        let hit = self.impact_tick();
        let before = self.age;
        self.age += dt / FIXED_DT;
        self.contact = before < hit && self.age >= hit;
        self.pose.phase = if self.age < hit - drive {
            0.30 * ((self.age - rise) / (hit - drive - rise)).max(0.)
        } else if self.age < hit {
            0.30 + 0.20 * (self.age - hit + drive) / drive
        } else if self.contact {
            0.50
        } else {
            (0.50 + 0.50 * (self.age - hit) / recovery).min(1.)
        };
    }
}

impl HeadlessSimulation {
    pub fn bot_melee_pose(&self, frame_id: u32) -> Option<MeleePose> {
        self.melee
            .rushes
            .iter()
            .find(|r| r.pose.frame_id == frame_id)
            .map(|r| r.pose)
    }

    /// Presentation samples the same clock for drawing, striking and stowing.
    pub fn bot_belt_lift(&self, frame_id: u32, alpha: f32) -> Option<f32> {
        let r = self
            .melee
            .rushes
            .iter()
            .find(|r| r.pose.frame_id == frame_id && r.belt)?;
        let t = (r.age - 1. + alpha.clamp(0., 1.)).max(0.);
        Some((t / DRAW).min(1.) * (1. - (t - r.recovered()) / STOW).clamp(0., 1.))
    }

    // Called only once the regular firing check has verified the first target.
    pub(in crate::sim) fn begin_bot_melee(&mut self, i: usize, enemy: u32) -> bool {
        use FrameModelKind::*;
        let f = self.frames[i];
        let c = &self.frame_combats[i];
        if !matches!(f.kind, Minuteman | Vanguard | IronwallSapper | Aegis)
            || !f.grounded
            || !f.dash_ready()
            || f.occupied_by_pilot
            || self.knox_controls_frame(f.id)
            || c.downed
            || c.limb(tool_arm(f.kind).unwrap_or(LimbSocket::RightArm))
                .severed
            || self
                .melee
                .rushes
                .iter()
                .any(|r| r.enemy == enemy || r.pose.frame_id == f.id)
        {
            return false;
        }
        let Some(d) = self.skirmish.as_ref() else {
            return false;
        };
        let Some(bot) = d.bot_frames.iter().find(|b| b.frame_id == f.id) else {
            return false;
        };
        if d.multiplayer_managed
            || d.scripted_objective.is_some()
            || d.zone_pos(bot.objective).is_none()
            || self
                .frame_owner_faction(enemy)
                .is_none_or(|team| team == bot.faction)
        {
            return false;
        }
        let Some(target) = self.frames.iter().find(|t| t.id == enemy) else {
            return false;
        };
        let offset = target.position - f.position;
        let distance = offset.with_y(0.).length();
        let spec = self.frame_variants.spec(f.kind);
        let reach = if tool_arm(f.kind).is_some() { 3.9 } else { 5.1 };
        let travel = spec.dash_speed * f.mobility.dash * spec.dash_duration.min(14. * FIXED_DT);
        if offset.y.abs() > 1.5 || !(2.7..=reach + travel).contains(&distance) {
            return false;
        }
        self.melee.rushes.push(Rush {
            pose: MeleePose {
                frame_id: f.id,
                kind: MeleeKind::Swing,
                phase: 0.,
                charging: false,
                charge: 0.,
                boosted: false,
            },
            enemy,
            objective: bot.objective,
            direction: offset.with_y(0.) / distance,
            belt: tool_arm(f.kind).is_some(),
            age: 0.,
            contact: false,
        });
        self.set_frame_shield_raised(f.id, false);
        true
    }

    pub(in crate::sim) fn cancel_bot_melee(&mut self, id: u32) {
        self.melee.rushes.retain(|r| r.pose.frame_id != id);
    }

    pub(in crate::sim) fn step_bot_melee(
        &mut self,
        i: usize,
        bot: &mut BotFrameState,
        dt: f32,
    ) -> bool {
        let Some(slot) = self
            .melee
            .rushes
            .iter()
            .position(|r| r.pose.frame_id == bot.frame_id)
        else {
            return false;
        };
        // A delayed dodge must not replay its old launch tick after recovery.
        self.cancel_evasion(i, bot);
        let mut r = self.melee.rushes[slot];
        let mut f = self.frames[i];
        let old_age = r.age;
        r.advance(dt);
        if !f.grounded
            || bot.objective != r.objective
            || self.frame_combats[i]
                .limb(tool_arm(f.kind).unwrap_or(LimbSocket::RightArm))
                .severed
            || r.age >= r.recovered() + if r.belt { STOW } else { 0. }
        {
            self.melee.rushes.swap_remove(slot);
            f.dash_remaining = 0.;
            self.frames[i] = f;
            bot.path.clear();
            bot.path_timer = 0.;
            return false;
        }

        let spec = self.frame_variants.spec(f.kind);
        let start = r.impact_tick() - 13.;
        let mut motion = Vec3::ZERO;
        f.ground_boost = false;
        if r.age >= start && r.age <= r.impact_tick() {
            // Brake against the near edge of every live Chassis. World
            // geometry is clipped by the same swept capsule used on patrol.
            let gap = 2. * self.frame_tuning.capsule_radius + 0.12;
            let mut speed = spec.dash_speed * f.mobility.dash;
            for other in &self.frame_combats {
                if other.frame_id == f.id || other.downed {
                    continue;
                }
                let delta = other.position - f.position;
                let along = delta.dot(r.direction);
                if delta.y.abs() < 7.
                    && along > 0.
                    && (delta.with_y(0.) - r.direction * along).length_squared() < gap * gap
                {
                    speed = speed.min(((along - gap) / dt).max(0.));
                }
            }
            if old_age < start && speed > 0.1 {
                f.start_dash(spec, r.direction);
                r.pose.boosted = true;
                self.frame_events
                    .push(FrameEvent::BoostDashed { frame_id: f.id });
            }
            if f.dash_remaining > 0. && speed > 0.1 {
                motion = r.direction * speed;
            } else {
                f.dash_remaining = 0.;
            }
        } else {
            f.dash_remaining = 0.;
        }

        // Plant both feet during the telegraph. Repeated zero-distance
        // projection can press the capsule into a broad flat floor.
        if motion == Vec3::ZERO && self.ground_below(f.position + Vec3::Y, 1.1).is_some() {
            f.velocity = Vec3::ZERO;
        } else {
            self.sweep_frame(&mut f, motion, dt);
        }
        f.yaw = (-r.direction.x).atan2(-r.direction.z);
        self.frames[i] = f;
        self.frame_combats[i].position = f.position;
        self.frame_combats[i].yaw = f.yaw;
        self.set_frame_shield_raised(f.id, false);
        self.step_frame_ik(i, f.position + 4. * Vec3::Y + r.direction * 6., dt);
        self.melee.rushes[slot] = r;
        true
    }

    // Wait until all combatants have moved and the director is back in
    // the simulation so Infantry, ownership and tickets are authoritative.
    pub(in crate::sim) fn resolve_bot_melee(&mut self) {
        if self
            .skirmish
            .as_ref()
            .is_none_or(|d| d.outcome != MatchOutcome::InProgress)
        {
            self.melee.rushes.clear();
            return;
        }
        for slot in 0..self.melee.rushes.len() {
            let r = self.melee.rushes[slot];
            if !r.contact {
                continue;
            }
            self.melee.rushes[slot].contact = false;
            let Some(i) = self.frames.iter().position(|f| f.id == r.pose.frame_id) else {
                continue;
            };
            if self.frame_combats[i].downed
                || self.stagger(r.pose.frame_id) > 0.
                || !self
                    .frames
                    .iter()
                    .any(|f| f.id == r.enemy && f.power != ChassisPowerState::Inert)
            {
                continue;
            }
            self.strike(self.frames[i], r.direction, r.pose, Some(r.enemy));
        }
    }
}
