use glam::{Mat4, Quat, Vec3};
use orbital_rebellion_engine::{
    ArmPoseSnapshot, ArmSide, ChassisPowerState, DroppedFrameWeaponSnapshot, FrameCombatSnapshot,
    FrameModelKind, FramePartKind, FrameRigDimensions, FrameRole, FrameSnapshot,
    FrameVariantCatalog, LimbSocket, SceneVertex, SeveredLimbDebrisSnapshot,
    SocketSparkSmokeSnapshot,
};

use crate::combat_visuals::append_oriented_box;
use crate::renderer::FrameDrawCall;

pub(crate) use equipment::{
    fit_rifle, hammer_center, is_hammer, shouldered, weapon_barrel, weapon_mount,
};
mod armor;
pub(crate) mod belt;
mod equipment;
mod linkages;
use equipment::{ArmGear, append_arm_gear, append_frame_weapon};

/// Bake each shell into the donor socket once, so shadows, detached
/// pauldrons and the cloth solver all see the same moving outer surface.
pub(crate) fn mount_shoulder(
    kind: FrameModelKind,
    left: bool,
    part: &mut crate::combat_visuals::viewmodel::Part,
) {
    let dims = FrameRigDimensions::for_kind(kind);
    let side = if left { ArmSide::Left } else { ArmSide::Right };
    let joint = dims.shoulder_offset(side) - dims.pauldron_offset(side)
        + crate::chassis::shoulder_lift(kind);
    let mut fittings = armor::Fittings {
        verts: &mut part.vertices,
        indices: &mut part.indices,
        rotation: Quat::IDENTITY,
    };
    fittings.shoulder(joint, kind, if left { -1. } else { 1. });
}

#[cfg(test)]
pub(crate) fn assert_support_grip(c: FrameCombatSnapshot) {
    let (seated, gear) = equipment::seat_support_hand(c);
    assert!(matches!(gear, ArmGear::Support { .. }), "{:?}", c.kind);
    let dims = FrameRigDimensions::for_kind(c.kind);
    for (arm, side) in [
        (seated.left_arm_pose, ArmSide::Left),
        (seated.right_arm_pose, ArmSide::Right),
    ] {
        assert!((arm.elbow.distance(arm.shoulder) - dims.upper_arm_len(side)).abs() < 0.001);
        assert!((arm.elbow.distance(arm.wrist) - dims.forearm_len(side)).abs() < 0.001);
    }
}

/// Navigation can advance an autonomous Chassis between arm IK updates.
/// Translate the whole chain to the interpolated socket, retaining its aim.
pub fn seat_arms(combat: &mut FrameCombatSnapshot) {
    let rot = combat.tilt_rotation();
    let dims = FrameRigDimensions::for_kind(combat.kind);
    for (side, pose) in [
        (ArmSide::Left, &mut combat.left_arm_pose),
        (ArmSide::Right, &mut combat.right_arm_pose),
    ] {
        let socket = combat.position + rot * dims.shoulder_offset(side);
        let delta = socket - pose.shoulder;
        pose.shoulder = socket;
        pose.elbow += delta;
        pose.wrist += delta;
    }
}

#[test]
fn navigation_preserves_the_shoulder_mount_and_forearm_direction() {
    let mut c = FrameCombatSnapshot::new(
        1,
        FrameModelKind::Minuteman,
        Vec3::ZERO,
        0.,
        &Default::default(),
    );
    rest_in_foundry(&mut c, 0.);
    let before = c.left_arm_pose;
    let movement = Vec3::new(8., 1., 0.);
    c.position += movement;
    seat_arms(&mut c);
    let after = c.left_arm_pose;
    assert!(after.shoulder.distance(before.shoulder + movement) < 1e-5);
    assert!((after.wrist - after.elbow).distance(before.wrist - before.elbow) < 1e-5);
}

/// Rest the mounted weapons beside the Chassis while preserving each arm's reach.
/// The simulation retains its combat pose and aim.
pub fn rest_in_foundry(combat: &mut FrameCombatSnapshot, time: f32) {
    let dims = FrameRigDimensions::for_kind(combat.kind);
    let rot = combat.tilt_rotation();
    for (side, pose, sign) in [
        (ArmSide::Left, &mut combat.left_arm_pose, -1.0),
        (ArmSide::Right, &mut combat.right_arm_pose, 1.0),
    ] {
        let idle = 0.03 * (time * 1.5 + sign).sin();
        pose.shoulder = combat.position + rot * dims.shoulder_offset(side);
        pose.elbow = pose.shoulder
            + rot * Vec3::new(0.5 * sign, -1.0, 0.03 + idle).normalize() * dims.upper_arm_len(side);
        pose.wrist = pose.elbow
            + rot
                * Vec3::new(0.08 * sign, -0.89, -0.62 + idle).normalize()
                * dims.forearm_len(side);
        pose.aim_dir = rot * Vec3::new(0.33 * sign, -0.82, -0.49 + idle).normalize();
        let carry = matches!(
            combat.kind,
            FrameModelKind::Minuteman | FrameModelKind::LonghunterRifleman
        ) && combat.primary_weapon.is_some();
        if carry {
            // The Militia balances its long guns on both palms when resting.
            pose.elbow = pose.shoulder
                + rot
                    * Vec3::new(0.31 * sign, -0.787, -0.47).normalize()
                    * dims.upper_arm_len(side);
            let fore = if side == ArmSide::Right {
                Vec3::new(-0.67, -0.404 + idle * 0.35, -0.73)
            } else {
                Vec3::new(0.32, -0.36 + idle, -0.84)
            };
            pose.wrist = pose.elbow + rot * fore.normalize() * dims.forearm_len(side);
            pose.aim_dir = rot * Vec3::new(-0.86, -0.375 + idle * 0.35, -0.21).normalize();
        } else if side == ArmSide::Right && combat.primary_weapon.is_some_and(is_hammer) {
            // Relax the elbow, letting the weight of the head tip the haft
            // below horizontal while the handle still crosses the palm.
            pose.elbow = pose.shoulder
                + rot * Vec3::new(0.54, -1., -0.07).normalize() * dims.upper_arm_len(side);
            let aim = Vec3::new(0.18, -0.30 + idle, -1.).normalize();
            pose.wrist = pose.elbow + rot * hammer_lower(aim, 0.16, 0.60) * dims.forearm_len(side);
            pose.aim_dir = rot * aim;
        } else if side == ArmSide::Right {
            let outward = match combat.kind.role() {
                FrameRole::Breacher => 0.46,
                FrameRole::Recon => 0.34,
                FrameRole::Sniper => 0.38,
                FrameRole::Assault => 0.37,
            };
            pose.aim_dir = rot * Vec3::new(outward, -0.91, -0.26 + idle).normalize();
        } else if combat.kind.role() == FrameRole::Breacher {
            pose.wrist = pose.elbow
                + rot * Vec3::new(-0.33, -0.83, -0.54 + idle).normalize() * dims.forearm_len(side);
        }
    }
}

/// Keep the buttstock at the hip and lift the barrel into the firing line.
/// Blend back to the simulated pose for high elevation and the finale.
pub fn brace_weapon(combat: &mut FrameCombatSnapshot, time: f32) {
    if combat.downed || combat.active_graft.is_some() {
        return;
    }
    let rot = combat.tilt_rotation();
    let side = ArmSide::Right;
    let dims = FrameRigDimensions::for_kind(combat.limb(LimbSocket::RightArm).origin_kind);
    let rifle = equipment::shouldered(combat);
    let arm = &mut combat.right_arm_pose;
    let aim = rot.inverse() * arm.aim_dir;
    let k = ((0.87 - aim.y.abs()) * 2.4).clamp(0., 1.);
    let breathe = 0.018 * (time * 2.3).sin();
    let upper = Vec3::new(0.59, -0.83, 0.11 + breathe).normalize();
    let fore = Vec3::new(0.21, aim.y - 0.08 + breathe, -0.91).normalize();
    let elbow = arm.shoulder + rot * upper * dims.upper_arm_len(side);
    arm.elbow = arm.elbow.lerp(elbow, k);
    arm.wrist = arm
        .wrist
        .lerp(elbow + rot * fore * dims.forearm_len(side), k);
    if combat.primary_weapon.is_some_and(is_hammer) {
        // Lift the elbow for the siege bore without pointing the forearm
        // down the barrel. Keep the simulated aim, even at high elevation.
        arm.elbow = arm.shoulder
            + rot
                * Vec3::new(0.48, -0.69 + 0.52 * aim.y, -0.77).normalize()
                * dims.upper_arm_len(side);
        arm.wrist =
            arm.elbow + rot * hammer_lower(aim, -0.23, 0.52 + breathe) * dims.forearm_len(side);
    } else if rifle {
        // Draw the stock into the pocket above the elbow. The shoulder girdle
        // will blade toward the support hand as the torso turns.
        arm.elbow = arm.shoulder + rot * Vec3::new(0.55, -0.79, 0.12);
        arm.wrist = arm.shoulder + rot * Vec3::new(-0.43, -0.56 + 0.42 * aim.y + breathe, -0.77);
    }
    if !combat.shield_raised {
        let dims = FrameRigDimensions::for_kind(combat.limb(LimbSocket::LeftArm).origin_kind);
        let left = &mut combat.left_arm_pose;
        left.elbow = left.shoulder
            + rot * Vec3::new(-0.54, -0.83, 0.04).normalize() * dims.upper_arm_len(ArmSide::Left);
        left.wrist = left.elbow
            + rot
                * Vec3::new(-0.12, -0.76, -0.64 + breathe).normalize()
                * dims.forearm_len(ArmSide::Left);
    }
}

/// The crown of the plate rides the upper arm with a shorter travel than
/// the elbow. Pivot around the actual arm socket, including raised Gen-IV
/// shoulders. Mesh, outer cowl and cloth all share this transform.
pub(crate) fn pauldron_pose(c: &FrameCombatSnapshot, left: bool) -> (Vec3, Quat) {
    let (side, socket, arm, sign) = if left {
        // Cloth is sampled from the combat pose before the draw list seats
        // the support hand. Use the same final elbow in both callers.
        let (seated, _) = equipment::seat_support_hand(*c);
        (
            ArmSide::Left,
            LimbSocket::LeftArm,
            seated.left_arm_pose,
            -1.,
        )
    } else {
        (ArmSide::Right, LimbSocket::RightArm, c.right_arm_pose, 1.)
    };
    let root = c.tilt_rotation();
    let dims = FrameRigDimensions::for_kind(c.kind);
    let rest = dims.pauldron_offset(side);
    if c.limb(socket).severed || c.downed {
        return (c.position + root * rest, root);
    }
    let upper = root.inverse() * (arm.elbow - arm.shoulder).normalize_or(-Vec3::Y);
    let reach = -upper.z;
    let lift = (upper.y + 0.82).clamp(0., 1.6);
    let outward = (sign * upper.x - 0.42).clamp(-0.45, 0.55);
    let swivel = Quat::from_rotation_y(sign * reach * 0.38)
        * Quat::from_rotation_x(reach * 0.51)
        * Quat::from_rotation_z(sign * (0.46 * lift + 0.37 * outward));
    let center = arm.shoulder + root * Vec3::new(sign * 0.048 * lift, 0.13 * lift, -0.082 * reach);
    let joint = root.inverse() * (arm.shoulder - c.position);
    (center + root * (swivel * (rest - joint)), root * swivel)
}

/// Forearm direction in facing space. Roll the forearm to present a
/// striking face, so the handle never has to spin inside a closed fist.
/// Projecting the lateral axis keeps the wrist stable on overhead swings.
pub(crate) fn hammer_lower(aim: Vec3, roll: f32, reach: f32) -> Vec3 {
    let shaft = aim.normalize_or(Vec3::NEG_Z);
    let down = shaft.cross(Vec3::X).normalize_or(Vec3::NEG_Y);
    (Quat::from_axis_angle(-shaft, roll) * down + shaft * reach).normalize()
}

/// Scratch memory belongs to a snapshot slot, independent of worker assignment.
/// Local indices are rebased once, during the upload to the GPU.
#[derive(Default)]
pub(crate) struct EquipmentBatch {
    pub(crate) vertices: Vec<SceneVertex>,
    pub(crate) indices: Vec<u32>,
    draws: Vec<FrameDrawCall>,
    pub(crate) pack: Option<crate::renderer::rigid::Pose>,
    graft: Option<(u32, Vec3, Quat, f32)>,
    worker: usize,
}

pub(crate) struct EquipmentInput<'a> {
    pub frames: &'a [FrameSnapshot],
    pub combats: &'a [FrameCombatSnapshot],
    pub strides: &'a std::collections::HashMap<u32, crate::motion::Stride>,
    pub variants: &'a FrameVariantCatalog,
    pub skip_frame_id: Option<u32>,
    pub overloaded_frame_id: Option<u32>,
    pub time_sec: f32,
    pub eye: Vec3,
}

#[derive(Default)]
pub(crate) struct Equipment {
    pub batches: Vec<EquipmentBatch>,
    active_grafts: Vec<(u32, Vec3, Quat, f32)>,
}

impl Equipment {
    /// Let the Infantry and first-person pass overlap with independent Frames.
    /// Only the owner thread assembles draw calls, in simulation order.
    pub fn prepare(
        &mut self,
        pool: Option<&rayon::ThreadPool>,
        input: EquipmentInput<'_>,
        actors: impl FnOnce() + Send,
    ) {
        use rayon::prelude::*;
        let batches = &mut self.batches;
        batches.resize_with(input.combats.len(), EquipmentBatch::default);
        if let Some(pool) = pool.filter(|_| !batches.is_empty()) {
            pool.install(|| {
                rayon::join(actors, || {
                    batches
                        .par_iter_mut()
                        .zip(input.combats)
                        .for_each(|(batch, combat)| {
                            batch.worker = rayon::current_thread_index().unwrap_or(0);
                            batch.prepare(&input, combat);
                        });
                })
            });
        } else {
            actors();
            for (batch, combat) in batches.iter_mut().zip(input.combats) {
                batch.worker = 0;
                batch.prepare(&input, combat);
            }
        }
    }

    pub fn worker_mask(&self) -> u64 {
        self.batches
            .iter()
            .filter(|b| !b.draws.is_empty())
            .fold(0, |mask, b| mask | (1 << b.worker))
    }

    pub fn collect_draws(&mut self, frame_draws: &mut Vec<FrameDrawCall>) {
        frame_draws.clear();
        self.active_grafts.clear();
        for batch in &self.batches {
            frame_draws.extend_from_slice(&batch.draws);
            self.active_grafts.extend(batch.graft);
        }
    }
}

impl EquipmentBatch {
    fn prepare(&mut self, input: &EquipmentInput<'_>, combat: &FrameCombatSnapshot) {
        let EquipmentInput {
            frames,
            strides,
            variants,
            skip_frame_id,
            overloaded_frame_id,
            time_sec,
            eye,
            ..
        } = *input;
        self.graft = None;
        self.pack = None;
        let frame_draws = &mut self.draws;
        let outlined_verts = &mut self.vertices;
        let outlined_indices = &mut self.indices;
        frame_draws.clear();
        outlined_verts.clear();
        outlined_indices.clear();
        let frame_snap = frames.iter().find(|f| f.id == combat.frame_id);
        let powered =
            frame_snap.is_some_and(|f| matches!(f.power, ChassisPowerState::Powered { .. }));
        let base_tint = if combat.downed {
            [0.34, 0.32, 0.30, 1.0]
        } else if powered {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            [0.66, 0.68, 0.72, 1.0]
        };
        let weathered_tint = |base: [f32; 4], primary: [f32; 4], rust: f32| {
            let w = (rust * 0.25).clamp(0.0, 0.25);
            [
                base[0] * (primary[0] * (1.0 - w) + 0.82 * w),
                base[1] * (primary[1] * (1.0 - w) + 0.64 * w),
                base[2] * (primary[2] * (1.0 - w) + 0.50 * w),
                base[3] * primary[3],
            ]
        };
        let chassis_style = variants.spec(combat.kind).visual;
        let tint = weathered_tint(
            base_tint,
            chassis_style.primary_tint,
            chassis_style.rust_weathering,
        );
        let tilt_rot = combat.tilt_rotation();

        if let Some(graft) = combat.active_graft {
            let target_pos = match graft.side {
                ArmSide::Left => combat.left_arm_pose.shoulder,
                ArmSide::Right => combat.right_arm_pose.shoulder,
            };
            self.graft = Some((graft.debris_id, target_pos, tilt_rot, graft.progress()));
        }

        if skip_frame_id == Some(combat.frame_id) {
            return;
        }

        let mut cosmetic = *combat;
        cosmetic.shield_raised |= strides
            .get(&combat.frame_id)
            .is_some_and(|stride| stride.lead_with_shield);
        let belt = strides.get(&combat.frame_id).and_then(|s| s.belt);
        let (seated, left_gear, right_gear) = if let Some(draw) = belt {
            // The two hands have independent sockets until the tool locks
            // back into its keeper. Do not run rifle IK a second time.
            if let Some((origin, rot)) = draw.supported_rifle
                && let Some(kind) = cosmetic.primary_weapon
            {
                append_frame_weapon(outlined_verts, outlined_indices, kind, origin, rot);
            }
            cosmetic.primary_weapon = None;
            (cosmetic, draw.left, draw.right)
        } else {
            let (seated, left) = equipment::seat_support_hand(cosmetic);
            (
                seated,
                left,
                cosmetic
                    .primary_weapon
                    .map_or(ArmGear::Free, ArmGear::Weapon),
            )
        };
        let combat = &seated;
        let dims = FrameRigDimensions::for_kind(combat.kind);

        // 1. Torso and legs.
        frame_draws.push(FrameDrawCall {
            stride: strides.get(&combat.frame_id).copied(),
            origin_kind: combat.kind,
            part: FramePartKind::TorsoAndLegs,
            model: Mat4::from_rotation_translation(tilt_rot, combat.position),
            tint,
        });
        let neck = combat.position + tilt_rot * dims.neck;
        let mut fittings = armor::Fittings {
            verts: outlined_verts,
            indices: outlined_indices,
            rotation: tilt_rot,
        };
        self.pack = Some(fittings.pack_pose(neck, powered, combat.kind, time_sec));
        if crate::chassis::available(combat.kind) {
            if combat.kind.role() == FrameRole::Recon {
                let lift = if combat.kind == FrameModelKind::Spectre {
                    0.46
                } else {
                    -0.21
                };
                fittings.outfit(neck + tilt_rot * Vec3::Y * lift, combat.kind);
            }
            fittings.hip_guards(
                combat.position,
                combat.kind,
                strides.get(&combat.frame_id).copied().unwrap_or_default(),
            );
            linkages::append(
                &mut fittings,
                combat,
                strides.get(&combat.frame_id).copied().unwrap_or_default(),
                eye,
            );
        } else {
            fittings.outfit(neck, combat.kind);
            fittings.skirt(combat.position, combat.kind);
            fittings.legs(
                combat.position,
                combat.kind,
                strides.get(&combat.frame_id).copied().unwrap_or_default(),
            );
            let overloaded = overloaded_frame_id == Some(combat.frame_id);
            fittings.core(neck, combat.kind, powered, overloaded, time_sec);
        }

        // 2. Head & pauldrons when unsevered, styled by each socket's origin variant.
        for (socket, part, offset) in [
            (LimbSocket::Head, FramePartKind::Head, dims.neck),
            (
                LimbSocket::LeftPauldron,
                FramePartKind::LeftPauldron,
                dims.left_pauldron,
            ),
            (
                LimbSocket::RightPauldron,
                FramePartKind::RightPauldron,
                dims.right_pauldron,
            ),
        ] {
            let state = combat.limb(socket);
            if !state.severed {
                let socket_style = variants.spec(state.origin_kind).visual;
                let socket_tint = weathered_tint(
                    base_tint,
                    socket_style.primary_tint,
                    socket_style.rust_weathering,
                );
                let (socket_pos, orient) = if socket == LimbSocket::Head {
                    let swivel = strides
                        .get(&combat.frame_id)
                        .map_or(Quat::IDENTITY, |stride| stride.head);
                    (combat.position + tilt_rot * offset, tilt_rot * swivel)
                } else {
                    pauldron_pose(combat, socket == LimbSocket::LeftPauldron)
                };
                fittings.rotation = orient;
                if socket == LimbSocket::Head && !crate::chassis::available(state.origin_kind) {
                    fittings.head(socket_pos, state.origin_kind);
                } else {
                    frame_draws.push(FrameDrawCall {
                        stride: None,
                        origin_kind: state.origin_kind,
                        part,
                        model: Mat4::from_rotation_translation(orient, socket_pos),
                        tint: socket_tint,
                    });
                    if crate::chassis::available(state.origin_kind) {
                        continue;
                    }
                    let left = socket == LimbSocket::LeftPauldron;
                    let shoulder = if left {
                        dims.left_shoulder
                    } else {
                        dims.right_shoulder
                    };
                    fittings.shoulder(
                        socket_pos + orient * (shoulder - offset),
                        state.origin_kind,
                        if left { -1. } else { 1. },
                    );
                }
            }
        }

        fittings.rotation = tilt_rot;
        for (socket, arm, right) in [
            (LimbSocket::LeftArm, combat.left_arm_pose, false),
            (LimbSocket::RightArm, combat.right_arm_pose, true),
        ] {
            let state = combat.limb(socket);
            if !state.severed && !crate::chassis::available(state.origin_kind) {
                fittings.forearm(arm.elbow, arm.wrist, state.origin_kind, right);
            }
        }

        // 3. Articulated LeftArm (adopts grafted origin_kind) + off-hand shield.
        let left_state = combat.limb(LimbSocket::LeftArm);
        if !left_state.severed {
            let left_style = variants.spec(left_state.origin_kind).visual;
            push_arm_draws(
                frame_draws,
                tilt_rot,
                left_state.origin_kind,
                ArmSide::Left,
                combat.left_arm_pose,
                weathered_tint(
                    base_tint,
                    left_style.primary_tint,
                    left_style.rust_weathering,
                ),
            );
            append_arm_gear(
                outlined_verts,
                outlined_indices,
                equipment::Wrist {
                    kind: left_state.origin_kind,
                    grip: strides.get(&combat.frame_id).map_or(0., |s| s.grip(false)),
                    right: false,
                    root: tilt_rot,
                    pose: combat.left_arm_pose,
                },
                left_gear,
            );
        }

        // 4. Articulated RightArm (adopts grafted origin_kind) + heavy Frame weapon at wrist.
        let right_state = combat.limb(LimbSocket::RightArm);
        if !right_state.severed {
            let right_style = variants.spec(right_state.origin_kind).visual;
            push_arm_draws(
                frame_draws,
                tilt_rot,
                right_state.origin_kind,
                ArmSide::Right,
                combat.right_arm_pose,
                weathered_tint(
                    base_tint,
                    right_style.primary_tint,
                    right_style.rust_weathering,
                ),
            );
            append_arm_gear(
                outlined_verts,
                outlined_indices,
                equipment::Wrist {
                    kind: right_state.origin_kind,
                    grip: strides.get(&combat.frame_id).map_or(0., |s| s.grip(true)),
                    right: true,
                    root: tilt_rot,
                    pose: combat.right_arm_pose,
                },
                right_gear,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn append_debris(
    equipment: &Equipment,
    frame_draws: &mut Vec<FrameDrawCall>,
    outlined_verts: &mut Vec<SceneVertex>,
    outlined_indices: &mut Vec<u32>,
    debris: &[SeveredLimbDebrisSnapshot],
    dropped_weapons: &[DroppedFrameWeaponSnapshot],
    variants: &FrameVariantCatalog,
    time_sec: f32,
) {
    let active_graft_targets = &equipment.active_grafts;
    // 5. Tumbling severed limbs (including forearm/hand + mounted gear) & magnetic Field Graft pull-in arcs.
    for d in debris {
        let mut draw_pos = d.position;
        let mut draw_rot = d.rotation;
        let debris_style = variants.spec(d.origin_kind).visual;
        let mut tint = [
            0.86 * debris_style.primary_tint[0],
            0.82 * debris_style.primary_tint[1],
            0.78 * debris_style.primary_tint[2],
            1.0,
        ];
        if let Some(&(_, socket_pos, target_rot, progress)) = active_graft_targets
            .iter()
            .find(|(id, _, _, _)| *id == d.id)
        {
            let s = progress * progress * (3.0 - 2.0 * progress);
            draw_pos = d.position.lerp(socket_pos, s);
            draw_rot = d.rotation.slerp(target_rot, s);
            let flash = 0.8 + 0.2 * (time_sec * 24.0).sin();
            tint = [0.55 * flash, 0.95 * flash, 1.15, 1.0];
            // Bright magnetic arc spark cubes jumping between debris and shoulder socket.
            let mid = (draw_pos + socket_pos) * 0.5
                + Vec3::new(
                    (time_sec * 17.0).sin() * 0.18,
                    (time_sec * 23.0).cos() * 0.18,
                    0.0,
                );
            append_oriented_box(
                outlined_verts,
                outlined_indices,
                mid,
                Quat::from_rotation_y(time_sec * 12.0),
                Vec3::splat(0.11),
                [0.42, 0.92, 1.0, 1.0],
            );
        }
        let mut fittings = armor::Fittings {
            verts: outlined_verts,
            indices: outlined_indices,
            rotation: draw_rot,
        };
        if d.part == FramePartKind::Head {
            fittings.head(draw_pos, d.origin_kind);
            continue;
        }
        if !crate::chassis::available(d.origin_kind)
            && matches!(
                d.part,
                FramePartKind::LeftPauldron | FramePartKind::RightPauldron
            )
        {
            let side = if d.part == FramePartKind::LeftPauldron {
                ArmSide::Left
            } else {
                ArmSide::Right
            };
            let dims = FrameRigDimensions::for_kind(d.origin_kind);
            fittings.shoulder(
                draw_pos + draw_rot * (dims.shoulder_offset(side) - dims.pauldron_offset(side)),
                d.origin_kind,
                if side == ArmSide::Left { -1. } else { 1. },
            );
        }
        frame_draws.push(FrameDrawCall {
            stride: None,
            origin_kind: d.origin_kind,
            part: d.part,
            model: Mat4::from_rotation_translation(draw_rot, draw_pos),
            tint,
        });
        // Render attached forearm/hand and mounted weapon/shield on severed arm assemblies.
        let dims = FrameRigDimensions::for_kind(d.origin_kind);
        let attached_fore = match d.part {
            FramePartKind::LeftUpperArm => Some((
                FramePartKind::LeftForearm,
                dims.left_elbow - dims.left_shoulder,
                dims.left_wrist - dims.left_shoulder,
                false,
            )),
            FramePartKind::RightUpperArm => Some((
                FramePartKind::RightForearm,
                dims.right_elbow - dims.right_shoulder,
                dims.right_wrist - dims.right_shoulder,
                true,
            )),
            _ => None,
        };
        if let Some((fore_part, elbow_off, wrist_off, is_right)) = attached_fore {
            if crate::chassis::available(d.origin_kind) {
                frame_draws.push(FrameDrawCall {
                    stride: None,
                    origin_kind: d.origin_kind,
                    part: fore_part,
                    model: Mat4::from_rotation_translation(
                        draw_rot,
                        draw_pos + draw_rot * elbow_off,
                    ),
                    tint,
                });
            }
            let wrist_pos = draw_pos + draw_rot * wrist_off;
            fittings.forearm(
                draw_pos + draw_rot * elbow_off,
                wrist_pos,
                d.origin_kind,
                is_right,
            );
            let gear = if is_right {
                d.mounted_weapon.map_or(ArmGear::Free, ArmGear::Weapon)
            } else if d.mounted_shield {
                ArmGear::Shield { raised: false }
            } else {
                ArmGear::Free
            };
            append_arm_gear(
                outlined_verts,
                outlined_indices,
                equipment::Wrist {
                    kind: d.origin_kind,
                    grip: 0.,
                    right: is_right,
                    root: draw_rot,
                    pose: ArmPoseSnapshot {
                        shoulder: draw_pos,
                        elbow: draw_pos + draw_rot * elbow_off,
                        wrist: wrist_pos,
                        aim_dir: draw_rot * Vec3::NEG_Z,
                    },
                },
                gear,
            );
        }
    }

    // 6. Dropped heavy Frame weapons spinning gently on the courtyard floor.
    for w in dropped_weapons {
        let bob = (time_sec * 2.2 + w.id as f32).sin() * 0.08;
        let rot =
            Quat::from_rotation_y(time_sec * 0.7 + w.id as f32) * Quat::from_rotation_z(-0.18);
        append_frame_weapon(
            outlined_verts,
            outlined_indices,
            w.kind,
            w.position + Vec3::Y * (0.65 + bob),
            rot,
        );
    }
}
// The metal bells stay on the backpack. Bend the plume into the slipstream,
// limiting deflection so a reverse cannot fire it back through the Chassis.
fn plume_axis(nozzle: Vec3, velocity: Vec3) -> Vec3 {
    (nozzle - (velocity * 0.021).clamp_length_max(0.43)).normalize()
}

#[test]
fn burst_plumes_trail_the_maneuver_but_clear_the_nozzle() {
    let nozzle = armor::AXIS;
    for velocity in [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ] {
        let plume = plume_axis(nozzle, velocity * 38.);
        assert!(plume.is_normalized() && plume.dot(nozzle) > 0.9);
        assert!(plume.dot(velocity) < nozzle.dot(velocity));
    }
}

pub fn append_exhaust(
    out: &mut crate::combat_visuals::DynamicMeshes,
    frames: &[FrameSnapshot],
    combats: &[FrameCombatSnapshot],
    skip: Option<u32>,
    hazards: &[SocketSparkSmokeSnapshot],
    camera: crate::renderer::CameraView,
    time: f32,
) {
    use crate::atmosphere::quad;
    for c in combats {
        if skip == Some(c.frame_id) || c.downed {
            continue;
        }
        let Some(frame) = frames.iter().find(|f| f.id == c.frame_id) else {
            continue;
        };
        if !matches!(frame.power, ChassisPowerState::Powered { .. }) {
            continue;
        }
        let rot = c.tilt_rotation();
        let neck = c.position + rot * FrameRigDimensions::for_kind(c.kind).neck;
        let power = if frame.boosting() || !frame.grounded {
            1.5
        } else {
            (frame.velocity.length() * 0.08).min(0.75)
        };
        let crown = c.kind.base_rig() == orbital_rebellion_engine::BaseRigLineage::CrownGen4;
        let jet = if crown {
            Vec3::new(0.23, 0.65, 1.)
        } else {
            Vec3::new(1., 0.43, 0.14)
        };
        let nozzle = rot * armor::AXIS;
        let axis = if frame.boosting() {
            plume_axis(nozzle, frame.velocity)
        } else {
            nozzle
        };
        let spill = neck + rot * Vec3::new(0., -1.24, 1.25);
        out.lights[1].include(camera.eye, spill, 2.03, jet * (0.68 + power));
        for sign in [-1., 1.] {
            let emitter =
                neck + rot * (armor::BELL * Vec3::new(sign, 1., 1.) + armor::AXIS * 0.028);
            let flicker = 0.92 + 0.08 * (time * 48. + sign * 2.).cos();
            let view = (camera.eye - emitter).normalize_or(Vec3::Z);
            let side = view.cross(axis).normalize_or(Vec3::X);
            let len = (0.49 + power * 0.98) * flicker;
            quad(
                out,
                emitter + axis * 0.07,
                side * 0.49,
                view.cross(side) * 0.49,
                (jet * 2.1).extend(0.24 * flicker).to_array(),
                20,
            );
            // Keep a soft circular throat visible looking along the axis,
            // where the side view of the exhaust cone collapses to a line.
            let projected = view.cross(axis).length();
            quad(
                out,
                emitter + axis * 0.10,
                side * 0.215,
                view.cross(side) * 0.215,
                (jet * 2.8 + Vec3::splat(1.45)).extend(0.58).to_array(),
                20,
            );
            if projected > 0.025 {
                quad(
                    out,
                    emitter + axis * (len * 0.5),
                    side * 0.31,
                    axis * (len * 0.5),
                    jet.extend((projected * 3.8).min(1.) * (0.57 + power * 0.20))
                        .to_array(),
                    43,
                );
            }
        }
    }
    for (i, h) in hazards.iter().enumerate() {
        let side = (camera.eye - h.world_pos)
            .cross(Vec3::Y)
            .normalize_or(Vec3::X);
        for k in 0..9 {
            let offset = 0.41 * i as f32 + 0.736 * k as f32;
            let age = (time * 2.3 + offset).fract();
            let velocity = Vec3::new((offset * 73.).sin(), 1.4, (offset * 39.).cos());
            let position = h.world_pos + age * velocity - Vec3::Y * 2.7 * age * age;
            let trail = (velocity - Vec3::Y * 5.4 * age) * 0.068;
            quad(
                out,
                position,
                side * 0.018,
                trail,
                [6., 1.94, 0.19, 1. - age],
                20,
            );
            let phase = (time * 0.54 + offset).fract();
            let r = 0.28 + 0.65 * phase;
            let center = h.world_pos + Vec3::new(0.41 * phase, 2.3 * phase, 0.);
            quad(
                out,
                center,
                side * r,
                Vec3::Y * r,
                [0.063, 0.061, 0.06, 0.61 * (1. - phase)],
                20,
            );
        }
    }
}

fn push_arm_draws(
    draws: &mut Vec<FrameDrawCall>,
    root: Quat,
    origin_kind: FrameModelKind,
    side: ArmSide,
    pose: ArmPoseSnapshot,
    tint: [f32; 4],
) {
    let dims = FrameRigDimensions::for_kind(origin_kind);
    let (upper_part, fore_part, upper_bind, fore_bind) = match side {
        ArmSide::Left => (
            FramePartKind::LeftUpperArm,
            FramePartKind::LeftForearm,
            (dims.left_elbow - dims.left_shoulder).normalize_or(Vec3::NEG_X),
            (dims.left_wrist - dims.left_elbow).normalize_or(Vec3::NEG_X),
        ),
        ArmSide::Right => (
            FramePartKind::RightUpperArm,
            FramePartKind::RightForearm,
            (dims.right_elbow - dims.right_shoulder).normalize_or(Vec3::X),
            (dims.right_wrist - dims.right_elbow).normalize_or(Vec3::X),
        ),
    };
    let upper_dir = (pose.elbow - pose.shoulder).normalize_or(upper_bind);
    let fore_dir = (pose.wrist - pose.elbow).normalize_or(fore_bind);
    let upper_rot = root * Quat::from_rotation_arc(upper_bind, root.inverse() * upper_dir);
    let fore_rot = root * Quat::from_rotation_arc(fore_bind, root.inverse() * fore_dir);

    draws.push(FrameDrawCall {
        stride: None,
        origin_kind,
        part: upper_part,
        model: Mat4::from_rotation_translation(upper_rot, pose.shoulder),
        tint,
    });
    // The original lower-arm meshes include a rigid, open hand. Their
    // replacement sleeve ends at the same wrist socket as a trimmed rig.
    if crate::chassis::available(origin_kind) {
        draws.push(FrameDrawCall {
            stride: None,
            origin_kind,
            part: fore_part,
            model: Mat4::from_rotation_translation(fore_rot, pose.elbow),
            tint,
        });
    }
}

fn orient_along(forward: Vec3) -> Quat {
    let f = forward.normalize_or(Vec3::NEG_Z);
    let right = f.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = right.cross(f).normalize_or(Vec3::Y);
    Quat::from_mat3(&glam::Mat3::from_cols(right, up, -f))
}
