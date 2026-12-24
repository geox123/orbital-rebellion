//! Solo melee runs on the same fixed clock as movement. The presentation
//! samples this clock, including the contact that actually changed the world.

use super::*;

mod bots;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeleeKind {
    Swing,
    Return,
    Finisher,
    Bash,
    Plunge,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeleePose {
    pub frame_id: u32,
    pub kind: MeleeKind,
    /// Normalized action progress. Hold at 0.30, impact at 0.50, finish at 1.
    pub phase: f32,
    pub charge: f32,
    pub charging: bool,
    pub boosted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeleeHit {
    pub frame_id: u32,
    pub position: Vec3,
    pub direction: Vec3,
    pub power: f32,
    pub blocked: bool,
    pub breached: bool,
}

impl MeleeKind {
    // Wind-up, downswing and follow-through lengths in 60 Hz animation frames.
    fn timing(self) -> (f32, f32, f32) {
        match self {
            Self::Swing => (8., 6., 19.),
            Self::Return => (6., 6., 18.),
            Self::Finisher => (12., 6., 24.),
            Self::Bash => (4., 5., 16.),
            Self::Plunge => (9., 6., 24.),
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Swing => Self::Return,
            Self::Return => Self::Finisher,
            _ => Self::Swing,
        }
    }
}

/// One reversible draw clock. Movement, grip animation and the attack
/// all read the same value, even after a tap during a partial return.
struct BeltTool {
    frame_id: u32,
    lift: f32,
    ready_ticks: f32,
}

fn tool_arm(kind: FrameModelKind) -> Option<LimbSocket> {
    match kind {
        FrameModelKind::Minuteman => Some(LimbSocket::RightArm),
        FrameModelKind::Vanguard => Some(LimbSocket::LeftArm),
        _ => None,
    }
}

#[derive(Default)]
pub(super) struct MeleeState {
    held: bool,
    pressed: bool,
    queued: bool,
    pose: Option<MeleePose>,
    belt: Option<BeltTool>,
    chain: Option<(MeleeKind, f32)>,
    stagger: HashMap<u32, f32>,
    hits: Vec<MeleeHit>,
    // Independent from the Pilot input, charge and combo clocks.
    rushes: Vec<bots::Rush>,
}

impl MeleeState {
    /// Hold the attack at phase zero until the tool clears its saddle.
    /// A bash needs the shield hand, so finish stowing before starting it.
    fn ready(&mut self, step: f32) -> bool {
        let Some(belt) = self.belt.as_mut() else {
            return true;
        };
        if self.pose.is_some_and(|p| p.kind != MeleeKind::Bash) {
            belt.ready_ticks = 15.;
            if belt.lift >= 1. {
                return true;
            }
            belt.lift += step / 24.;
            if belt.lift >= 1. - 1e-6 {
                belt.lift = 1.;
            }
        } else if self.pose.is_none() && belt.ready_ticks > 0. {
            belt.ready_ticks -= step;
        } else {
            belt.lift -= step / 26.;
            if belt.lift < 1e-6 {
                self.belt = None;
            }
        }
        false
    }

    pub(super) fn arm_lost(&mut self, frame_id: u32, kind: FrameModelKind, socket: LimbSocket) {
        if self.belt.as_ref().is_some_and(|b| b.frame_id == frame_id)
            && tool_arm(kind) == Some(socket)
        {
            self.cancel();
        }
    }

    pub(super) fn tick(&mut self, dt: f32) {
        self.stagger.retain(|_, t| {
            *t -= dt;
            *t > 0.
        });
        if let Some((_, time)) = &mut self.chain {
            *time -= dt;
            if *time <= 0. {
                self.chain = None;
            }
        }
    }

    pub(super) fn cancel(&mut self) {
        self.held = false;
        self.pressed = false;
        self.queued = false;
        self.pose = None;
        self.belt = None;
        self.chain = None;
    }
}

impl HeadlessSimulation {
    /// Sample immediately before each solo tick. A press shorter than one tick
    /// is still a tap. Holding by itself cannot auto-repeat a charged attack.
    pub fn set_melee_input(&mut self, held: bool, pressed: bool) {
        self.melee.held = held;
        self.melee.pressed |= pressed;
    }

    pub fn melee_pose(&self) -> Option<MeleePose> {
        self.melee
            .pose
            .filter(|pose| pose.kind != MeleeKind::Bash || self.melee.belt.is_none())
    }

    /// Frame id and linear draw progress. Zero is stowed, one is in hand.
    pub fn belt_tool_pose(&self) -> Option<(u32, f32)> {
        self.melee.belt.as_ref().map(|b| (b.frame_id, b.lift))
    }

    pub fn drain_melee_hits(&mut self) -> Vec<MeleeHit> {
        std::mem::take(&mut self.melee.hits)
    }

    pub fn stagger(&self, frame_id: u32) -> f32 {
        self.melee
            .stagger
            .get(&frame_id)
            .map_or(0., |t| (t / 0.36).min(1.))
    }

    pub(super) fn prepare_melee(
        &mut self,
        index: usize,
        frame: &mut FrameSnapshot,
        input: PilotInput,
        dt: f32,
    ) {
        let state = &mut self.melee;
        let combat = &self.frame_combats[index];
        if self
            .skirmish
            .as_ref()
            .is_some_and(|d| d.multiplayer_managed || d.pilot_downed)
            || combat.downed
            || input.graft
            || combat.active_graft.is_some()
            || self.finale.as_ref().is_some_and(|d| d.is_boarding_locked())
        {
            state.cancel();
            return;
        }

        let pressed = std::mem::take(&mut state.pressed);
        let held = std::mem::take(&mut state.held);
        let shield = combat.has_offhand_shield && !combat.limb(LimbSocket::LeftArm).severed;
        let tool = tool_arm(frame.kind);
        let armed = !combat.limb(tool.unwrap_or(LimbSocket::RightArm)).severed;
        if let Some(belt) = state.belt.as_mut() {
            if belt.frame_id != frame.id || !armed || tool.is_none() {
                state.cancel();
                return;
            }
            // Don't delay returning to guard after the last strike.
            if input.shield_block && state.pose.is_none() {
                belt.ready_ticks = 0.;
            }
        }
        if let Some(pose) = state.pose {
            let usable = if pose.kind == MeleeKind::Bash {
                shield
            } else {
                armed
            };
            if pose.frame_id != frame.id || !usable {
                state.cancel();
                return;
            }
            // Buffer one follow-up in recovery. A charge-release is not another press.
            state.queued |= pressed && pose.phase >= 0.5;
        } else if pressed || state.queued {
            state.queued = false;
            let kind = if shield && input.shield_block {
                MeleeKind::Bash
            } else if !armed {
                state.cancel();
                return;
            } else if !frame.grounded && (frame.hop_cooldown > 0. || frame.velocity.y.abs() > 1.) {
                MeleeKind::Plunge
            } else {
                state
                    .chain
                    .map_or(MeleeKind::Swing, |(kind, _)| kind.next())
            };
            state.chain = None;
            if tool.is_some() && kind != MeleeKind::Bash {
                state.belt.get_or_insert(BeltTool {
                    frame_id: frame.id,
                    lift: 0.,
                    ready_ticks: 0.,
                });
            }
            state.pose = Some(MeleePose {
                frame_id: frame.id,
                kind,
                boosted: frame.boosting(),
                phase: 0.,
                charging: false,
                charge: 0.,
            });
        }
        let Some(pose) = state.pose.as_mut() else {
            return;
        };
        let (rise, _, _) = pose.kind.timing();
        pose.boosted |= frame.boosting() && pose.phase < 0.5;
        pose.charging =
            held && pose.phase <= 0.30 && !matches!(pose.kind, MeleeKind::Bash | MeleeKind::Plunge);
        if pose.charging && state.belt.is_some() {
            // Drawing and winding up both count toward the same 48-tick
            // full charge as the other Frames.
            pose.charge = (pose.charge + dt / (48. * FIXED_DT)).min(1.);
        } else if pose.charging && pose.phase >= 0.30 {
            pose.charge = (pose.charge + dt / ((48. - rise) * FIXED_DT)).min(1.);
        }
        if pose.kind == MeleeKind::Plunge && (0.30..0.5).contains(&pose.phase) {
            // Accelerate the dive late enough to see lift from a standing hop.
            frame.velocity.y = frame.velocity.y.min(-7.) - 34. * dt;
        }

        if pose.phase < 0.5 || frame.boosting() {
            // A dash supplies the lunge and consumes the normal dash cooldown.
            // Other Frames use limb hitboxes, not world solids. Brake before
            // crossing a target's center so the fist can connect on the way in.
            let speed = frame.velocity.with_y(0.).length();
            if speed > 0.1 {
                let dir = frame.velocity.with_y(0.) / speed;
                let mut allowed = speed;
                for target in &self.frame_combats {
                    if target.frame_id == frame.id || target.downed {
                        continue;
                    }
                    let delta = target.position - frame.position;
                    let depth = delta.dot(dir);
                    if depth > 0.
                        && delta.y.abs() < 5.
                        && (delta.with_y(0.) - dir * depth).length_squared() < 3.24
                    {
                        allowed = allowed.min(((depth - 2.9) / dt).max(0.));
                    }
                }
                frame.velocity.x = dir.x * allowed;
                frame.velocity.z = dir.z * allowed;
            }
        }
    }

    pub(super) fn resolve_melee(&mut self, frame: FrameSnapshot, forward: Vec3, dt: f32) {
        let step = dt / FIXED_DT;
        if !self.melee.ready(step) {
            return;
        }
        let Some(pose) = self.melee.pose.as_mut() else {
            return;
        };
        let (rise, drive, recovery) = pose.kind.timing();
        if pose.phase < 0.30 {
            pose.phase += 0.30 * step / rise;
            if pose.phase >= 0.30 - 1e-6 {
                pose.phase = 0.30;
            }
        } else if pose.phase < 0.50 {
            if !pose.charging {
                pose.phase += 0.20 * step / drive;
                if pose.phase >= 0.50 - 1e-6 {
                    if pose.kind == MeleeKind::Plunge && !frame.grounded {
                        pose.phase = 0.49;
                        return;
                    }
                    pose.phase = 0.50;
                    let strike = *pose;
                    self.strike(frame, forward, strike, None);
                }
            }
        } else {
            pose.phase += 0.50 * step / recovery;
            if pose.phase >= 1. - 1e-6 {
                self.melee.chain = Some((pose.kind, 0.50));
                self.melee.pose = None;
            }
        }
    }

    fn strike(
        &mut self,
        frame: FrameSnapshot,
        forward: Vec3,
        pose: MeleePose,
        reserved: Option<u32>,
    ) {
        use MeleeKind::*;
        let hammer = matches!(
            frame.kind,
            FrameModelKind::IronwallSapper | FrameModelKind::Aegis
        );
        // The longer pick reaches slightly farther than the axe. Both
        // retain enough charged reach to open the Breach Yard workshop.
        let (reach, damage_scale) = match (pose.kind, frame.kind) {
            (Bash, _) => (3.55, if hammer { 138. } else { 102. }),
            (_, FrameModelKind::Minuteman) => (4.10 + 0.8 * pose.charge, 116.),
            (_, FrameModelKind::Vanguard) => (3.90 + 0.95 * pose.charge, 122.),
            _ if hammer => (5.3, 138.),
            _ => (3.95 + pose.charge, 102.),
        };
        let strength: f32 = match pose.kind {
            Swing => 0.70,
            Return => 0.78,
            Finisher => 1.18,
            Bash => 0.55,
            Plunge => 1.25,
        };
        let power = (strength + 0.65 * pose.charge + if pose.boosted { 0.2 } else { 0. }).min(1.5);
        let can_breach = hammer || pose.charge >= 0.999 || matches!(pose.kind, Finisher | Plunge);
        let mut hit = MeleeHit {
            frame_id: frame.id,
            position: frame.position,
            direction: forward,
            power,
            blocked: false,
            breached: false,
        };
        // Sample the near edge of the arc at torso and knee height. Prefer a
        // central target. Every sample is clipped by the first world solid, and
        // the entire swing can resolve only once, even on a shared seam.
        let left = pose.kind != Bash && tool_arm(frame.kind) == Some(LimbSocket::LeftArm);
        let side = if (pose.kind == Return) ^ left {
            -1.
        } else {
            1.
        };
        for (angle, height) in [
            (0., 3.65),
            (0., 1.05),
            (0.28 * side, 3.65),
            (-0.28 * side, 3.65),
            (0.23 * side, 1.05),
            (-0.23 * side, 1.05),
        ] {
            let dir = Quat::from_rotation_y(angle) * forward;
            let origin = frame.position + Vec3::Y * height;
            let (distance, target) =
                self.raycast_combat_targets(origin, dir, reach, Some(frame.id));
            if target.is_none() && distance >= reach {
                continue;
            }
            // A bot commits to one opponent. A new obstruction or a dodge
            // can spoil the strike, even after the lunge has begun.
            if let Some(enemy) = reserved
                && !matches!(target, Some(CombatHitTarget::FrameLimb { frame_id, .. }) if frame_id == enemy)
            {
                return;
            }
            hit.position = origin + dir * distance;
            hit.direction = dir;
            match target {
                Some(target) => {
                    let attacker = if reserved.is_some() {
                        self.frame_owner_faction(frame.id)
                    } else {
                        self.skirmish.as_ref().map(|d| d.config.pilot_faction)
                    };
                    if let Some(faction) = attacker {
                        let team = match target {
                            CombatHitTarget::FrameLimb { frame_id, .. } => {
                                self.frame_owner_faction(frame_id)
                            }
                            CombatHitTarget::Infantry(i) => self.infantry_faction(i),
                            _ => None,
                        };
                        if team == Some(faction) {
                            return;
                        }
                    }
                    let damage = power * damage_scale;
                    if let CombatHitTarget::FrameLimb { frame_id, socket } = target {
                        let Some(defender) =
                            self.frame_combats.iter().find(|c| c.frame_id == frame_id)
                        else {
                            return;
                        };
                        let frontal = yaw_basis(defender.yaw).0.dot(-dir) > 0.1;
                        hit.blocked = frontal
                            && defender.shield_raised
                            && defender.has_offhand_shield
                            && !defender.limb(LimbSocket::LeftArm).severed;
                        self.damage_limb_with_guard(frame_id, socket, damage, frontal);
                        if !hit.blocked
                            || matches!(pose.kind, Bash | Plunge)
                            || pose.charge >= 0.999
                        {
                            let stagger = if pose.kind == Bash {
                                0.55
                            } else {
                                power * 0.31
                            };
                            self.melee.stagger.insert(
                                frame_id,
                                if hit.blocked { stagger * 0.45 } else { stagger },
                            );
                        }
                    } else {
                        self.apply_combat_hit(Some(target), damage);
                    }
                }
                None => {
                    let ray = Ray::new(
                        Vector::new(origin.x, origin.y, origin.z),
                        Vector::new(dir.x, dir.y, dir.z),
                    );
                    let dispatcher = DefaultQueryDispatcher;
                    if let Some((handle, _)) =
                        self.query_pipeline(&dispatcher)
                            .cast_ray(&ray, distance + 0.001, true)
                        && self.cover.can_break(handle, can_breach)
                    {
                        hit.breached = self.break_cover(handle, hit.position, dir, false);
                    }
                    hit.blocked = !hit.breached;
                }
            }
            self.melee.hits.push(hit);
            return;
        }
        if pose.kind == Plunge {
            // A dive can collapse the span underneath the Pilot.
            let origin = frame.position + Vec3::Y;
            let ray = Ray::new(Vector::new(origin.x, origin.y, origin.z), -Vector::Y);
            let dispatcher = DefaultQueryDispatcher;
            if let Some((handle, distance)) =
                self.query_pipeline(&dispatcher).cast_ray(&ray, 1.5, true)
            {
                hit.position = origin - Vec3::Y * distance;
                hit.direction = -Vec3::Y;
                hit.breached = self.break_cover(handle, hit.position, hit.direction, true);
                self.melee.hits.push(hit);
            }
        }
    }
}
