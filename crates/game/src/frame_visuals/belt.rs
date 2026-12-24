//! Pick and boarding axe. The empty keeper stays on the moving waist.
//! The hand targets the keeper on approach, then carries the same tool.
use super::equipment::{self, ArmGear, WEAPON_WRIST, support_grip, tool_wrist};
use crate::motion::Stride;
use glam::{Quat, Vec3, vec3};
use orbital_rebellion_engine::{
    ArmPoseSnapshot, ArmSide, FrameCombatSnapshot, FrameModelKind, FrameRigDimensions, LimbSocket,
    MeleeKind, MeleePose,
};

#[derive(Clone, Copy)]
pub(crate) struct Socket {
    pub center: Vec3,
    pub palm: Quat,
}

#[derive(Clone, Copy)]
pub(crate) struct Draw {
    pub held: Socket,
    pub(super) left: ArmGear,
    pub(super) right: ArmGear,
    pub(crate) supported_rifle: Option<(Vec3, Quat)>,
}

#[cfg(test)]
pub(crate) fn assert_grip(tool: Socket, arm: ArmPoseSnapshot, right: bool) {
    assert!((arm.wrist - tool.palm * tool_wrist(right)).distance(tool.center) < 0.001);
    assert!((tool.palm * Vec3::Y).dot(arm.aim_dir) > 0.999);
}

fn ease(t: f32) -> f32 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

/// A diagonal quick-release rail presents the wrapped section at the hip.
/// The elbow can clear the hip armor without reaching behind the thigh.
pub(crate) fn keeper(c: &FrameCombatSnapshot, stride: Stride) -> Socket {
    let militia = c.kind == FrameModelKind::Minuteman;
    let side = if militia { 1. } else { -1. };
    let body = c.tilt_rotation();
    let height = if militia { 4.02 } else { 3.88 };
    let (anchor, pelvis, trail) = stride.belt_pose(vec3(side * 1.36, height, 0.17));
    let palm = body
        * pelvis
        * Quat::from_rotation_y(-side * 0.14)
        * Quat::from_rotation_x(-1.94 + trail * 0.56);
    Socket {
        center: c.position + body * anchor,
        palm,
    }
}

fn solve(
    arm: &mut ArmPoseSnapshot,
    side: ArmSide,
    dims: FrameRigDimensions,
    target: Vec3,
    pole: Vec3,
) {
    let upper = dims.upper_arm_len(side);
    let lower = dims.forearm_len(side);
    let reach = target - arm.shoulder;
    let d = reach
        .length()
        .clamp((upper - lower).abs() + 0.015, upper + lower - 0.008);
    let axis = reach.normalize_or(Vec3::NEG_Y);
    let along = (d * d + upper * upper - lower * lower) / (2. * d);
    let bend = pole
        .reject_from_normalized(axis)
        .normalize_or(axis.any_orthonormal_vector());
    arm.elbow = arm.shoulder + axis * along + bend * (upper * upper - along * along).max(0.).sqrt();
    arm.wrist = arm.shoulder + axis * d;
}

// Shoulder-relative grip and hand orientation. The leading hip turns
// before the elbow drives forward. The edge catches up at phase 0.5.
fn stroke(side: f32, pose: Option<MeleePose>) -> (Vec3, Quat) {
    let guard = vec3(side * 0.56, -0.83, -1.17);
    let angle = vec3(-0.40, -side * 0.22, -side * 0.13);
    let facing = |a: Vec3| {
        Quat::from_rotation_y(a.y) * Quat::from_rotation_z(a.z) * Quat::from_rotation_x(a.x)
    };
    let Some(p) = pose else {
        return (guard, facing(angle));
    };
    let t = p.phase;
    let reverse = p.kind == MeleeKind::Return;
    let high = matches!(p.kind, MeleeKind::Finisher | MeleeKind::Plunge);
    let (wind, raised, low, follow) = if high {
        (
            vec3(side * 0.58, 1.52, -0.33),
            vec3(0.55, 0., -side * 0.19),
            vec3(-side * 0.40, -1.75, -1.05),
            vec3(-2.21, side * 0.32, 0.),
        )
    } else if reverse {
        (
            vec3(-side * 1.19, -0.82, -1.44),
            vec3(-1.14, side * 0.64, side * 0.98),
            vec3(side * 1.34, 0.36, -1.12),
            vec3(-0.52, -side * 0.76, side * 0.82),
        )
    } else {
        (
            vec3(side * 1.02, 0.77 + 0.36 * p.charge, -0.72),
            vec3(0.19, -side * 0.72, -side * 0.66),
            vec3(-side * 1.43, -1.08, -1.29),
            vec3(-1.82, side * 0.76, -side * 0.79),
        )
    };
    let contact = vec3(-side * 0.66, if high { -0.84 } else { -0.70 }, -2.15);
    let cut = vec3(
        if high { -1.94 } else { -1.75 },
        side * 0.19,
        if high {
            -0.09 * side
        } else if reverse {
            1.32 * side
        } else {
            -0.92 * side
        },
    );
    let coil = ease(t / 0.29);
    let drive = ease((t - 0.29) / 0.21);
    let snap = ease((t - 0.34) / 0.16);
    let through = ease((t - 0.50) / 0.19);
    let recover = ease((t - 0.69) / 0.31);
    let hand = guard
        .lerp(wind, coil)
        .lerp(contact, drive)
        .lerp(low, through)
        .lerp(guard, recover);
    let rotation = facing(angle)
        .slerp(facing(raised), coil)
        .slerp(facing(cut), snap)
        .slerp(facing(follow), through)
        .slerp(facing(angle), recover);
    (hand, rotation)
}

pub(crate) fn draw(
    c: &mut FrameCombatSnapshot,
    stride: Stride,
    root: Quat,
    pose: Option<MeleePose>,
) -> Option<Draw> {
    let pick = match c.kind {
        FrameModelKind::Minuteman => true,
        FrameModelKind::Vanguard => false,
        _ => return None,
    };
    let side = if pick { 1. } else { -1. };
    let (working, supporting, near, far) = if pick {
        (
            ArmSide::Right,
            ArmSide::Left,
            LimbSocket::RightArm,
            LimbSocket::LeftArm,
        )
    } else {
        (
            ArmSide::Left,
            ArmSide::Right,
            LimbSocket::LeftArm,
            LimbSocket::RightArm,
        )
    };
    if c.limb(near).severed || c.downed || c.active_graft.is_some() {
        return None;
    }
    let dims = FrameRigDimensions::for_kind(c.limb(near).origin_kind);
    let carry_dims = FrameRigDimensions::for_kind(c.limb(far).origin_kind);
    let far_gone = c.limb(far).severed;
    let home = keeper(c, stride);
    let lift = stride.lift;
    let reach = ease(lift / 0.416);
    let take = ease((lift - 0.45) / 0.55);
    let buckle = c.has_offhand_shield;
    let gun = c.primary_weapon;
    let tilt = c.tilt_rotation();
    let weapon = super::orient_along(c.right_arm_pose.aim_dir);
    let (seated, gear) = equipment::seat_support_hand(*c);
    *c = seated;
    let (arm, carry) = if pick {
        (&mut c.right_arm_pose, &mut c.left_arm_pose)
    } else {
        (&mut c.left_arm_pose, &mut c.right_arm_pose)
    };

    // As the fingers leave their first contact, lower the gun on the
    // other hand. On the pick side that hand is under the fore-end.
    let lower = ease(lift / 0.60);
    let carry_target = carry.shoulder + root * vec3(-side * 0.67, -1.60, -0.47);
    let pole = (carry.elbow - carry.shoulder).lerp(root * vec3(-side * 0.68, -0.25, 0.66), lower);
    solve(
        carry,
        supporting,
        carry_dims,
        carry.wrist.lerp(carry_target, lower),
        pole,
    );
    let down = root * vec3(-side * 0.57, -0.80, -0.90).normalize();
    let rifle = weapon.slerp(super::orient_along(down), lower);
    carry.aim_dir = rifle * Vec3::NEG_Z;
    let mut supported_rifle = None;
    let carrying = match gun {
        Some(kind) if pick && !far_gone && !equipment::is_hammer(kind) => {
            let (offset, rotation) = support_grip(rifle, gun);
            supported_rifle = Some((carry.wrist - offset - rifle * WEAPON_WRIST, rifle));
            ArmGear::Support {
                rotation,
                buckler: buckle,
            }
        }
        Some(_) if pick => {
            // Sling a siege weapon or a rifle with no support arm.
            supported_rifle = Some((
                c.position + tilt * vec3(-0.9, 4.83, 1.05),
                tilt * Quat::from_rotation_x(-1.32),
            ));
            ArmGear::Free
        }
        Some(kind) => ArmGear::Weapon(kind),
        _ => ArmGear::Free,
    };

    let initial = match gear {
        ArmGear::Support { rotation, .. } if !pick => rotation,
        _ if pick && gun.is_some_and(equipment::is_hammer) => {
            equipment::hammer_center(*arm).1 * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
        }
        _ if pick && gun.is_some() => weapon,
        _ => super::orient_along(arm.wrist - arm.elbow),
    };
    let (goal, cut) = stroke(side, pose);
    let palm = initial.slerp(home.palm, reach).slerp(root * cut, take);
    let offset = palm * tool_wrist(pick);
    let bow = 4. * reach * (1. - reach);
    let clear = 4. * take * (1. - take);
    let target = arm
        .wrist
        .lerp(home.center + offset, reach)
        .lerp(arm.shoulder + root * goal + offset, take)
        + root
            * vec3(
                side * (0.46 * bow + 0.61 * clear),
                0.16 * bow,
                -0.21 * clear,
            );
    let pole = (arm.elbow - arm.shoulder).lerp(
        root * vec3(side * 0.81, -0.39 - 0.28 * take, 0.86 - 0.50 * take),
        reach,
    );
    solve(arm, working, dims, target, pole);
    arm.aim_dir = palm * Vec3::Y;
    let held = if lift > 0.45 {
        Socket {
            center: arm.wrist - offset,
            palm,
        }
    } else {
        home
    };
    let close = (1. - ease(lift / 0.18)) + ease((lift - 0.32) / 0.13);
    let work = ArmGear::Draw {
        rotation: palm,
        close,
        buckler: !pick && buckle,
    };
    let (left, right) = if pick {
        (carrying, work)
    } else {
        (work, carrying)
    };
    Some(Draw {
        held,
        left,
        right,
        supported_rifle,
    })
}
