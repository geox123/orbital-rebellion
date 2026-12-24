//! Melee is sampled from the attack clock. The hips turn first and the
//! tool overtakes the wrist at impact. All offsets are in facing space.
use super::ease;
use glam::{Quat, Vec3, vec3};
use orbital_rebellion_engine::{
    ArmPoseSnapshot, ArmSide, FrameCombatSnapshot, FrameRigDimensions, LimbSocket, MeleeKind,
    MeleePose,
};

#[derive(Default, Clone, Copy)]
pub(super) struct Strike {
    pub(super) pose: Option<MeleePose>,
    pub engaged: f32,
    pub turn: f32,
    pub bank: f32,
    pub pitch: f32,
    pub drop: f32,
    pub transfer: Vec3,
}

impl Strike {
    pub(super) fn sample(
        pose: Option<MeleePose>,
        last: Option<MeleePose>,
        dt: f32,
        clock: f32,
    ) -> Self {
        let Some(mut p) = pose else {
            return Self::default();
        };
        // Smooth the fixed-step samples above 60 Hz, but never ease
        // through a new attack or pass the contact tick late.
        if let Some(prev) = last
            && p.kind == prev.kind
            && p.phase > prev.phase
            && p.phase != 0.5
        {
            p.phase = prev.phase + (p.phase - prev.phase) * (dt * 60.).clamp(0., 1.);
        }
        let t = p.phase;
        let side = match p.kind {
            MeleeKind::Return | MeleeKind::Bash => -1.,
            _ => 1.,
        };
        let slam = matches!(p.kind, MeleeKind::Finisher | MeleeKind::Plunge);
        let strength = (if slam { 1.18 } else { 1. }) + p.charge * 0.24;
        let reach = if p.boosted { 1.28 } else { 1. };
        let tension = if p.charging {
            p.charge * (clock * 12.).sin()
        } else {
            0.
        };
        let engaged = ease(t / 0.29) * (1. - ease((t - 0.67) / 0.33));
        let coil = ease(t / 0.24) * (1. - ease((t - 0.29) / 0.18));
        let drive = ease((t - 0.29) / 0.19) * (1. - ease((t - 0.51) / 0.22));
        let finish = ease((t - 0.51) / 0.19) * (1. - ease((t - 0.70) / 0.30));
        let swing = if slam { 0.67 } else { 1. };
        Self {
            pose: Some(p),
            engaged,
            turn: side * swing * (-0.57 * strength * coil + 0.52 * drive + 0.71 * finish),
            bank: side * (0.10 * coil - 0.104 * drive - 0.14 * finish),
            pitch: (0.105 * coil - 0.237 * drive - 0.26 * finish) * strength + tension * 0.012,
            drop: (0.20 * coil + 0.30 * drive + 0.39 * finish) * strength - tension * 0.016,
            transfer: vec3(
                side * (0.19 * coil - 0.15 * drive - 0.24 * finish),
                0.,
                0.12 * coil - reach * (0.26 * drive + 0.11 * finish),
            ),
        }
    }

    pub(super) fn pose_arms(self, c: &mut FrameCombatSnapshot, root: Quat, heavy: bool) -> bool {
        let Some(p) = self.pose else { return false };
        let bash = matches!(p.kind, MeleeKind::Bash);
        let reverse = matches!(p.kind, MeleeKind::Return);
        let slam = matches!(p.kind, MeleeKind::Finisher | MeleeKind::Plunge);
        let hit = ease((p.phase - 0.30) / 0.20);
        let follow = ease((p.phase - 0.51) / 0.19);
        let stroke = |a: Vec3, b: Vec3, d: Vec3| a.lerp(b, hit).lerp(d, follow);
        let place = |arm: &mut ArmPoseSnapshot,
                     side,
                     dims: FrameRigDimensions,
                     upper: Vec3,
                     lower: Vec3,
                     aim: Vec3| {
            let elbow = arm.shoulder + root * upper.normalize() * dims.upper_arm_len(side);
            let wrist = elbow + root * lower.normalize() * dims.forearm_len(side);
            arm.elbow = arm.elbow.lerp(elbow, self.engaged);
            arm.wrist = arm.wrist.lerp(wrist, self.engaged);
            let aim = root * aim.normalize();
            arm.aim_dir = arm.aim_dir.lerp(aim, self.engaged).normalize_or(aim);
        };
        let shield =
            c.has_offhand_shield && !c.limb(LimbSocket::LeftArm).severed && (heavy || bash);
        if shield {
            // Pull the shield outside the hammer arc or ram it forward
            // with a short, nearly straight left arm.
            let (upper, lower, aim) = if bash {
                (
                    stroke(
                        vec3(-0.49, -1., 0.36),
                        vec3(0.36, -0.42, -1.),
                        vec3(0.07, -0.72, -1.),
                    ),
                    stroke(
                        vec3(0.34, 0.58, -1.),
                        vec3(0.45, -0.28, -1.),
                        vec3(0.54, 0.16, -1.),
                    ),
                    stroke(
                        vec3(-0.25, 0.14, -1.),
                        vec3(0.15, -0.05, -1.),
                        vec3(-0.10, 0.09, -1.),
                    ),
                )
            } else {
                (
                    stroke(
                        vec3(-0.59, -0.59, -0.75),
                        vec3(-0.90, -0.74, 0.18),
                        vec3(-0.76, -1., 0.56),
                    ),
                    // Keep the shield forward through the wind-up. Its
                    // rim clears the swing, then closes back toward guard.
                    vec3(-0.11 - 0.16 * hit, 0.16 - 0.23 * hit + 0.12 * follow, -0.89),
                    vec3(-0.30 - 0.75 * hit + 0.41 * follow, 0.04, -0.87),
                )
            };
            let dims = FrameRigDimensions::for_kind(c.limb(LimbSocket::LeftArm).origin_kind);
            place(&mut c.left_arm_pose, ArmSide::Left, dims, upper, lower, aim);
        }
        if !c.limb(LimbSocket::RightArm).severed {
            let (upper, lower, aim) = if bash {
                (
                    vec3(0.79, -0.64, 0.46),
                    if heavy {
                        crate::frame_visuals::hammer_lower(vec3(0.46, 0.64, -0.65), 0.18, 0.29)
                    } else {
                        vec3(0.32, 0.41, -0.89)
                    },
                    vec3(0.46, 0.64, -0.65),
                )
            } else if heavy {
                // The elbow leads the arc. The forearm then turns the flat
                // of the hammer through the hit, reversing for the return.
                let wind = if reverse {
                    (vec3(0.18, -0.83, -0.66), vec3(-0.78, -0.54, -0.41))
                } else if slam {
                    (vec3(0.63, 0.77, 0.55), vec3(0.19, 1., 0.42))
                } else {
                    (
                        vec3(0.81, 0.31, 0.51),
                        vec3(0.93, 0.63 + p.charge * 0.71, -0.26),
                    )
                };
                let end = if reverse {
                    (vec3(0.86, 0.11, -0.79), vec3(1., 0.44, -0.45))
                } else if slam {
                    (vec3(0.34, -1., -0.39), vec3(-0.16, -1., -0.69))
                } else {
                    (vec3(0.08, -0.65, -1.), vec3(-0.66, -0.69, -0.69))
                };
                // Follow the arc on the sphere. A linear blend cuts
                // across the inside of the arc and whips past vertical.
                let unroll = ease((p.phase - 0.325) / 0.175);
                let contact = vec3(-0.13, if slam { -0.35 } else { -0.30 }, -1.).normalize();
                let aim = wind
                    .1
                    .normalize()
                    .slerp(contact, unroll)
                    .slerp(end.1.normalize(), follow);
                let roll = if slam {
                    0.14 - 0.22 * hit - 0.10 * follow
                } else {
                    let side = if reverse { -1. } else { 1. };
                    -0.79 + side * (0.24 * (1. - hit) - 0.13 * follow)
                };
                let reach = 0.25 + 0.42 * unroll - 0.17 * follow;
                (
                    stroke(wind.0, vec3(0.23, -0.37, -1.), end.0),
                    crate::frame_visuals::hammer_lower(aim, roll, reach),
                    aim,
                )
            } else {
                // Thrust the rifle's armored fore-end. The normal two-hand
                // fit is applied afterward, including borrowed weapons.
                let hand = if reverse { -1. } else { 1. };
                (
                    stroke(
                        vec3(0.8, -0.69, 0.25),
                        vec3(0.42, -0.47, -1.),
                        vec3(0.31, -0.67, -0.89),
                    ),
                    stroke(
                        vec3(-0.5, 0.3, -0.8),
                        vec3(-0.71, -0.20, -1.),
                        vec3(-0.81, -0.28, -0.91),
                    ),
                    stroke(
                        vec3(0.25 * hand, 0.38, -1.),
                        vec3(-0.08, -0.31, -1.),
                        vec3(-0.58 * hand, -0.51, -1.),
                    ),
                )
            };
            let dims = FrameRigDimensions::for_kind(c.limb(LimbSocket::RightArm).origin_kind);
            place(
                &mut c.right_arm_pose,
                ArmSide::Right,
                dims,
                upper,
                lower,
                aim,
            );
        }
        shield
    }
}
