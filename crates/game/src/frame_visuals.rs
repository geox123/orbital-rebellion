use glam::{Mat4, Quat, Vec3};
use orbital_rebellion_engine::{
    ArmPoseSnapshot, ArmSide, ChassisPowerState, DroppedFrameWeaponSnapshot, FrameCombatSnapshot,
    FrameModelKind, FramePartKind, FrameRigDimensions, FrameSnapshot, FrameWeaponKind, LimbSocket,
    SceneVertex, SeveredLimbDebrisSnapshot, SocketSparkSmokeSnapshot,
};

use crate::combat_visuals::append_oriented_box;
use crate::renderer::FrameDrawCall;

/// Builds articulated sub-mesh draw calls for all 7m Tactical Frames and tumbling severed debris,
/// plus dynamic cel-shaded gear (7m weapons, buckler shields, dropped heavy pickups, sparks, smoke).
#[allow(clippy::too_many_arguments)]
pub fn build_frame_visuals(
    frame_draws: &mut Vec<FrameDrawCall>,
    outlined_verts: &mut Vec<SceneVertex>,
    outlined_indices: &mut Vec<u32>,
    frames: &[FrameSnapshot],
    combats: &[FrameCombatSnapshot],
    debris: &[SeveredLimbDebrisSnapshot],
    dropped_weapons: &[DroppedFrameWeaponSnapshot],
    hazards: &[SocketSparkSmokeSnapshot],
    skip_frame_id: Option<u32>,
    time_sec: f32,
) {
    frame_draws.clear();

    // Active magnetic Field Graft targets keyed by debris_id so each pulled limb levitates smoothly.
    let mut active_graft_targets: Vec<(u32, Vec3, Quat, f32)> = Vec::new();

    for combat in combats {
        let frame_snap = frames.iter().find(|f| f.id == combat.frame_id);
        let powered = frame_snap.is_some_and(|f| matches!(f.power, ChassisPowerState::Powered { .. }));
        let tint = if combat.downed {
            [0.34, 0.32, 0.30, 1.0]
        } else if powered {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            [0.66, 0.68, 0.72, 1.0]
        };
        let tilt_rot = combat.tilt_rotation();

        if let Some(graft) = combat.active_graft {
            let target_pos = match graft.side {
                ArmSide::Left => combat.left_arm_pose.shoulder,
                ArmSide::Right => combat.right_arm_pose.shoulder,
            };
            active_graft_targets.push((graft.debris_id, target_pos, tilt_rot, graft.progress()));
        }

        if skip_frame_id == Some(combat.frame_id) {
            continue;
        }

        let dims = FrameRigDimensions::for_kind(combat.kind);

        // 1. Torso and legs.
        frame_draws.push(FrameDrawCall {
            origin_kind: combat.kind,
            part: FramePartKind::TorsoAndLegs,
            model: Mat4::from_rotation_translation(tilt_rot, combat.position),
            tint,
        });

        // 2. Head & pauldrons when unsevered.
        for (socket, part, offset) in [
            (LimbSocket::Head, FramePartKind::Head, dims.neck),
            (LimbSocket::LeftPauldron, FramePartKind::LeftPauldron, dims.left_pauldron),
            (LimbSocket::RightPauldron, FramePartKind::RightPauldron, dims.right_pauldron),
        ] {
            let state = combat.limb(socket);
            if !state.severed {
                frame_draws.push(FrameDrawCall {
                    origin_kind: state.origin_kind,
                    part,
                    model: Mat4::from_rotation_translation(tilt_rot, combat.position + tilt_rot * offset),
                    tint,
                });
            }
        }

        // 3. Articulated LeftArm (adopts grafted origin_kind) + off-hand buckler shield.
        let left_state = combat.limb(LimbSocket::LeftArm);
        if !left_state.severed {
            push_arm_draws(
                frame_draws,
                left_state.origin_kind,
                ArmSide::Left,
                combat.left_arm_pose,
                tint,
            );
            if combat.has_offhand_shield {
                let shield_rot = orient_along(combat.left_arm_pose.aim_dir);
                let shield_pos = combat.left_arm_pose.wrist
                    + shield_rot * Vec3::new(-0.18, 0.0, if combat.shield_raised { -0.35 } else { -0.10 });
                let shield_col = match left_state.origin_kind {
                    FrameModelKind::Minuteman => [0.22, 0.28, 0.40, 1.0],
                    FrameModelKind::RoyalDragoon => [0.88, 0.86, 0.82, 1.0],
                };
                append_oriented_box(
                    outlined_verts,
                    outlined_indices,
                    shield_pos,
                    shield_rot,
                    Vec3::new(0.62, 0.92, 0.14),
                    shield_col,
                );
            }
        }

        // 4. Articulated RightArm (adopts grafted origin_kind) + heavy Frame weapon at wrist.
        let right_state = combat.limb(LimbSocket::RightArm);
        if !right_state.severed {
            push_arm_draws(
                frame_draws,
                right_state.origin_kind,
                ArmSide::Right,
                combat.right_arm_pose,
                tint,
            );
            if let Some(wpn) = combat.primary_weapon {
                let wpn_rot = orient_along(combat.right_arm_pose.aim_dir);
                let wpn_pos = combat.right_arm_pose.wrist + wpn_rot * Vec3::new(0.0, -0.05, -0.75);
                append_frame_weapon(outlined_verts, outlined_indices, wpn, wpn_pos, wpn_rot);
            }
        }
    }

    // 5. Tumbling severed limbs (including forearm/hand + mounted gear) & magnetic Field Graft pull-in arcs.
    for d in debris {
        let mut draw_pos = d.position;
        let mut draw_rot = d.rotation;
        let mut tint = [0.86, 0.82, 0.78, 1.0];
        if let Some(&(_, socket_pos, target_rot, progress)) =
            active_graft_targets.iter().find(|(id, _, _, _)| *id == d.id)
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
        frame_draws.push(FrameDrawCall {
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
            frame_draws.push(FrameDrawCall {
                origin_kind: d.origin_kind,
                part: fore_part,
                model: Mat4::from_rotation_translation(draw_rot, draw_pos + draw_rot * elbow_off),
                tint,
            });
            let wrist_pos = draw_pos + draw_rot * wrist_off;
            if is_right
                && let Some(wpn) = d.mounted_weapon
            {
                append_frame_weapon(outlined_verts, outlined_indices, wpn, wrist_pos, draw_rot);
            } else if !is_right && d.mounted_shield {
                let shield_col = match d.origin_kind {
                    FrameModelKind::Minuteman => [0.22, 0.28, 0.40, 1.0],
                    FrameModelKind::RoyalDragoon => [0.88, 0.86, 0.82, 1.0],
                };
                append_oriented_box(
                    outlined_verts,
                    outlined_indices,
                    wrist_pos,
                    draw_rot,
                    Vec3::new(0.62, 0.92, 0.14),
                    shield_col,
                );
            }
        }
    }

    // 6. Dropped heavy Frame weapons spinning gently on the courtyard floor.
    for w in dropped_weapons {
        let bob = (time_sec * 2.2 + w.id as f32).sin() * 0.08;
        let rot = Quat::from_rotation_y(time_sec * 0.7 + w.id as f32) * Quat::from_rotation_z(-0.18);
        append_frame_weapon(
            outlined_verts,
            outlined_indices,
            w.kind,
            w.position + Vec3::Y * (0.42 + bob),
            rot,
        );
    }

    // 7. Showering amber sparks and rising charcoal smoke cubes at severed Chassis sockets.
    for (i, h) in hazards.iter().enumerate() {
        let phase = (time_sec * 3.1 + i as f32 * 0.73).fract();
        let spark_offset = Vec3::new(
            (time_sec * 9.0 + i as f32).sin() * 0.35,
            0.25 - phase * 1.1,
            (time_sec * 7.0 + i as f32 * 1.7).cos() * 0.35,
        );
        append_oriented_box(
            outlined_verts,
            outlined_indices,
            h.world_pos + spark_offset,
            Quat::from_rotation_x(time_sec * 8.0),
            Vec3::splat(0.08 * (1.0 - phase * 0.5)),
            [1.0, 0.68, 0.16, 1.0],
        );
        let smoke_phase = (time_sec * 0.85 + i as f32 * 0.41).fract();
        let smoke_pos = h.world_pos + Vec3::new(smoke_phase * 0.45, 0.35 + smoke_phase * 2.4, 0.0);
        let smoke_size = 0.16 + smoke_phase * 0.28;
        append_oriented_box(
            outlined_verts,
            outlined_indices,
            smoke_pos,
            Quat::from_rotation_y(time_sec * 1.1 + i as f32),
            Vec3::splat(smoke_size),
            [0.14, 0.14, 0.16, 1.0],
        );
    }
}

fn push_arm_draws(
    draws: &mut Vec<FrameDrawCall>,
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
    let upper_rot = Quat::from_rotation_arc(upper_bind, upper_dir);
    let fore_rot = Quat::from_rotation_arc(fore_bind, fore_dir);

    draws.push(FrameDrawCall {
        origin_kind,
        part: upper_part,
        model: Mat4::from_rotation_translation(upper_rot, pose.shoulder),
        tint,
    });
    draws.push(FrameDrawCall {
        origin_kind,
        part: fore_part,
        model: Mat4::from_rotation_translation(fore_rot, pose.elbow),
        tint,
    });
}

fn orient_along(forward: Vec3) -> Quat {
    let f = forward.normalize_or(Vec3::NEG_Z);
    let ref_up = if f.y.abs() > 0.94 { Vec3::Z } else { Vec3::Y };
    let right = f.cross(ref_up).normalize_or(Vec3::X);
    let up = right.cross(f).normalize_or(Vec3::Y);
    Quat::from_mat3(&glam::Mat3::from_cols(right, up, -f))
}

fn append_frame_weapon(
    verts: &mut Vec<SceneVertex>,
    indices: &mut Vec<u32>,
    kind: FrameWeaponKind,
    origin: Vec3,
    rot: Quat,
) {
    let parts: &[(Vec3, Vec3, [f32; 4])] = match kind {
        FrameWeaponKind::FrameRailMusket => &[
            // 7m colonial walnut stock + twin magnetic steel rails + brass capacitor core.
            (Vec3::new(0.0, -0.06, 0.85), Vec3::new(0.11, 0.16, 0.65), [0.42, 0.24, 0.12, 1.0]),
            (Vec3::new(-0.08, 0.06, -0.55), Vec3::new(0.04, 0.07, 1.25), [0.20, 0.23, 0.28, 1.0]),
            (Vec3::new(0.08, 0.06, -0.55), Vec3::new(0.04, 0.07, 1.25), [0.20, 0.23, 0.28, 1.0]),
            (Vec3::new(0.0, 0.05, 0.05), Vec3::new(0.06, 0.10, 0.42), [0.88, 0.70, 0.26, 1.0]),
        ],
        FrameWeaponKind::CrownHeavyAutocannon => &[
            // Porcelain-white shroud + satin graphite rotary receiver + crimson & gold drum.
            (Vec3::new(0.0, 0.02, 0.35), Vec3::new(0.15, 0.18, 0.72), [0.88, 0.87, 0.84, 1.0]),
            (Vec3::new(0.0, 0.04, -0.78), Vec3::new(0.09, 0.09, 0.88), [0.24, 0.25, 0.28, 1.0]),
            (Vec3::new(0.18, -0.14, 0.28), Vec3::new(0.12, 0.18, 0.26), [0.74, 0.16, 0.18, 1.0]),
            (Vec3::new(0.0, 0.22, 0.22), Vec3::new(0.08, 0.06, 0.32), [0.82, 0.66, 0.28, 1.0]),
        ],
    };
    for &(local, half, color) in parts {
        append_oriented_box(verts, indices, origin + rot * local, rot, half, color);
    }
}
