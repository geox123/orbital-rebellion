use std::path::PathBuf;

use glam::Vec3;
use orbital_rebellion_engine::{
    ArmSide, FIXED_DT, FrameCombatEvent, FrameEvent, FrameModelKind, FramePartKind, FramePrototype,
    FrameRigDimensions, FrameTuning, FrameWeaponKind, HeadlessSimulation, LimbSocket, PilotInput,
    PilotTuning, SectorScene, limb_local_bounds, solve_two_bone_ik,
};

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(rel)
}

fn load_combat_sim() -> HeadlessSimulation {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    let pilot_tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let frame_tuning = FrameTuning::load_ron(repo_path("assets/tuning/frame.ron")).unwrap();
    HeadlessSimulation::with_frame_tuning(&scene, pilot_tuning, frame_tuning)
}

fn settle(sim: &mut HeadlessSimulation, ticks: u32) {
    for _ in 0..ticks {
        sim.step(PilotInput::default(), FIXED_DT);
    }
}

fn embark_frame(sim: &mut HeadlessSimulation, frame_id: u32, pos: Vec3, yaw: f32) {
    sim.set_frame_pose(frame_id, pos, yaw);
    sim.set_pilot_pose(pos + Vec3::new(0.0, 0.05, 2.2), yaw, 0.0);
    settle(sim, 3);
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.snapshot().active_frame_id, Some(frame_id));
}

#[test]
fn rigged_prototypes_partition_into_articulated_parts_and_aiming_arm_tracks_across_uneven_terrain()
{
    for kind in [FrameModelKind::Minuteman, FrameModelKind::RoyalDragoon] {
        let proto = FramePrototype::load_glb(kind, repo_path(kind.default_glb_path()))
            .expect("prototype glb loads");
        let mut total_part_tris = 0usize;
        for part in FramePartKind::ALL {
            let m = proto.parts.mesh(part);
            assert!(
                !m.vertices.is_empty() && !m.indices.is_empty(),
                "{kind:?} part {} must be non-empty",
                part.label()
            );
            total_part_tris += m.indices.len() / 3;
        }
        assert_eq!(
            total_part_tris,
            proto.mesh.indices.len() / 3,
            "{kind:?} partitioned triangle count must preserve full mesh"
        );
        let dims = FrameRigDimensions::for_kind(kind);
        assert!(
            (proto.parts.right_arm_rig.upper_len - dims.upper_arm_len(ArmSide::Right)).abs() < 0.05
        );
        assert!(
            (proto.parts.right_arm_rig.fore_len - dims.forearm_len(ArmSide::Right)).abs() < 0.05
        );
    }

    // Analytic two-bone IK preserves exact segment lengths and stays finite at extremes.
    let (elbow, wrist) = solve_two_bone_ik(Vec3::ZERO, Vec3::new(0.0, 0.0, -10.0), Vec3::NEG_Y, 1.0, 1.0);
    assert!(elbow.is_finite() && wrist.is_finite());
    assert!((elbow.length() - 1.0).abs() < 1e-3);
    assert!(((wrist - elbow).length() - 1.0).abs() < 1e-3);

    let mut sim = load_combat_sim();
    let frame_id = sim
        .frames()
        .into_iter()
        .find(|f| f.kind == FrameModelKind::Minuteman)
        .unwrap()
        .id;

    // Stand on the sloped BalconyRamp (x=14.6, z in [-2.0, 5.0], rising toward -Z).
    embark_frame(&mut sim, frame_id, Vec3::new(14.6, 1.9, 1.5), 0.0);
    for _ in 0..45 {
        sim.step(
            PilotInput {
                look_delta_y: -0.6,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    let tilted = sim
        .frame_combat_snapshot(frame_id)
        .expect("frame combat snapshot exists");
    assert!(
        tilted.ground_normal.y < 0.96,
        "expected Frame ground normal to sample sloped ramp, got {:?}",
        tilted.ground_normal
    );
    let snap = sim.snapshot();
    let cam = sim
        .compute_frame_camera(frame_id, snap.yaw, snap.pitch, snap.camera_mode)
        .unwrap();
    assert!(
        (cam.weapon_muzzle - tilted.right_arm_pose.wrist).length() < 0.25,
        "expected weapon_muzzle to follow IK wrist"
    );
    let to_aim = (cam.aim_point - tilted.right_arm_pose.shoulder).normalize();
    assert!(
        tilted.right_arm_pose.aim_dir.dot(to_aim) > 0.92,
        "expected right arm IK aim_dir to converge toward crosshair aim_point (dot={})",
        tilted.right_arm_pose.aim_dir.dot(to_aim)
    );
    assert!(tilted.right_arm_pose.elbow.is_finite() && tilted.right_arm_pose.wrist.is_finite());
}

#[test]
fn destroying_limbs_applies_penalties_buffers_via_pauldrons_and_spawns_tumbling_debris_with_sparks()
{
    let mut sim = load_combat_sim();
    let frame_id = sim
        .frames()
        .into_iter()
        .find(|f| f.kind == FrameModelKind::Minuteman)
        .unwrap()
        .id;
    let dragoon_id = sim
        .frames()
        .into_iter()
        .find(|f| f.kind == FrameModelKind::RoyalDragoon)
        .unwrap()
        .id;

    embark_frame(&mut sim, frame_id, Vec3::new(-5.5, 0.05, 2.5), 0.0);

    // 1. Off-hand shield halves incoming damage while raised.
    sim.step(
        PilotInput {
            shield_block: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(sim.frame_combat_snapshot(frame_id).unwrap().shield_raised);
    let _ = sim.drain_frame_combat_events();
    sim.damage_frame_limb(frame_id, LimbSocket::Core, 40.0);
    let after_shield = sim.frame_combat_snapshot(frame_id).unwrap().limb(LimbSocket::Core);
    assert!(
        (after_shield.durability - 380.0).abs() < 1e-2,
        "shield should halve 40 dmg to 20 (400->380), got {}",
        after_shield.durability
    );
    assert!(sim.drain_frame_combat_events().iter().any(|e| matches!(
        e,
        FrameCombatEvent::LimbDamaged {
            mitigated_by_shield: true,
            ..
        }
    )));
    // Drop shield guard.
    sim.step(PilotInput::default(), FIXED_DT);

    // 2. Pauldron absorbs 50% of RightArm damage while intact; once destroyed, buffer stops.
    let _ = sim.drain_frame_combat_events();
    sim.damage_frame_limb(frame_id, LimbSocket::RightArm, 40.0);
    let c = sim.frame_combat_snapshot(frame_id).unwrap();
    assert!((c.limb(LimbSocket::RightArm).durability - 90.0).abs() < 1e-2);
    assert!((c.limb(LimbSocket::RightPauldron).durability - 45.0).abs() < 1e-2);
    assert!(sim.drain_frame_combat_events().iter().any(|e| matches!(
        e,
        FrameCombatEvent::LimbDamaged {
            socket: LimbSocket::RightArm,
            buffered_by_pauldron: true,
            ..
        }
    )));
    sim.damage_frame_limb(frame_id, LimbSocket::RightPauldron, 100.0);
    assert!(
        sim.frame_combat_snapshot(frame_id)
            .unwrap()
            .limb(LimbSocket::RightPauldron)
            .severed
    );
    let _ = sim.drain_frame_combat_events();
    sim.damage_frame_limb(frame_id, LimbSocket::RightArm, 20.0);
    assert!(
        (sim.frame_combat_snapshot(frame_id)
            .unwrap()
            .limb(LimbSocket::RightArm)
            .durability
            - 70.0)
            .abs()
            < 1e-2,
        "after pauldron destruction, arm must take 100% of incoming damage (90->70)"
    );
    assert!(sim.drain_frame_combat_events().iter().any(|e| matches!(
        e,
        FrameCombatEvent::LimbDamaged {
            socket: LimbSocket::RightArm,
            buffered_by_pauldron: false,
            ..
        }
    )));

    // 3. Destroying Head degrades optics/comms and spawns neck sparks/smoke.
    let _ = sim.drain_frame_combat_events();
    sim.damage_frame_limb(frame_id, LimbSocket::Head, 100.0);
    let c = sim.frame_combat_snapshot(frame_id).unwrap();
    assert!(c.limb(LimbSocket::Head).severed);
    assert!(c.optics_comms_degraded);
    assert!(
        sim.socket_hazards()
            .iter()
            .any(|s| s.frame_id == frame_id && s.socket == LimbSocket::Head)
    );
    assert!(sim.drain_frame_combat_events().iter().any(|e| matches!(
        e,
        FrameCombatEvent::OpticsCommsDegraded { frame_id: id } if *id == frame_id
    )));

    // 4. Destroying LeftArm drops off-hand shield (blocking shield_block) and spawns non-salvageable debris.
    let _ = sim.drain_frame_combat_events();
    sim.damage_frame_limb(frame_id, LimbSocket::LeftArm, 300.0);
    let c = sim.frame_combat_snapshot(frame_id).unwrap();
    assert!(c.limb(LimbSocket::LeftArm).severed);
    assert!(!c.has_offhand_shield);
    assert!(!c.shield_raised);
    assert!(sim.drain_frame_combat_events().iter().any(|e| matches!(
        e,
        FrameCombatEvent::OffhandShieldLost { frame_id: id } if *id == frame_id
    )));
    sim.step(
        PilotInput {
            shield_block: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(
        !sim.frame_combat_snapshot(frame_id).unwrap().shield_raised,
        "shield_block must fail after LeftArm is severed"
    );
    let living_left_debris = sim
        .severed_debris()
        .into_iter()
        .find(|d| d.source_frame_id == frame_id && d.socket == LimbSocket::LeftArm)
        .expect("severed LeftArm debris exists");
    assert_eq!(
        living_left_debris.salvageable_arm, None,
        "ruined 0-HP arm severed from a living Frame must not be salvageable"
    );

    // 5. Destroying RightArm drops primary weapon onto ground and blocks firing.
    let _ = sim.drain_frame_combat_events();
    sim.damage_frame_limb(frame_id, LimbSocket::RightArm, 300.0);
    let c = sim.frame_combat_snapshot(frame_id).unwrap();
    assert!(c.limb(LimbSocket::RightArm).severed);
    assert_eq!(c.primary_weapon, None);
    assert!(
        sim.dropped_frame_weapons()
            .iter()
            .any(|w| w.kind == FrameWeaponKind::FrameRailMusket)
    );
    let evs = sim.drain_frame_combat_events();
    assert!(evs.iter().any(|e| matches!(
        e,
        FrameCombatEvent::PrimaryWeaponDropped {
            frame_id: id,
            weapon: FrameWeaponKind::FrameRailMusket,
        } if *id == frame_id
    )));
    sim.step(
        PilotInput {
            fire: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(sim.drain_frame_combat_events().iter().any(|e| matches!(
        e,
        FrameCombatEvent::PrimaryWeaponOffline { frame_id: id } if *id == frame_id
    )));

    // Tumbling debris moves physically under gravity with angular spin.
    let debris_before = sim
        .severed_debris()
        .into_iter()
        .find(|d| d.source_frame_id == frame_id && d.socket == LimbSocket::RightArm)
        .expect("severed RightArm debris spawned");
    assert!(debris_before.angular_velocity.length() > 0.5);
    settle(&mut sim, 20);
    let debris_after = sim
        .severed_debris()
        .into_iter()
        .find(|d| d.id == debris_before.id)
        .unwrap();
    assert!(
        (debris_after.position - debris_before.position).length() > 0.25,
        "expected physical tumbling debris motion"
    );
    assert!(
        debris_after.rotation.dot(debris_before.rotation).abs() < 0.99,
        "expected debris to rotate/tumble"
    );

    // 6. Critical Core damage sets warning, 0 Core auto-ejects occupied Pilot and downs the Frame.
    let _ = sim.drain_frame_combat_events();
    let _ = sim.drain_frame_events();
    sim.damage_frame_limb(frame_id, LimbSocket::Core, 300.0);
    assert!(sim.active_frame().unwrap().critical_eject_warning);
    assert!(sim.drain_frame_combat_events().iter().any(|e| matches!(
        e,
        FrameCombatEvent::CoreCritical { frame_id: id } if *id == frame_id
    )));
    sim.damage_frame_limb(frame_id, LimbSocket::Core, 200.0);
    assert!(sim.frame_combat_snapshot(frame_id).unwrap().downed);
    assert_eq!(sim.snapshot().active_frame_id, None);
    assert!(sim.drain_frame_events().iter().any(|e| matches!(
        e,
        FrameEvent::PilotEjected { frame_id: id, .. } if *id == frame_id
    )));

    // Actual Pilot rifle hitscan shot hits RoyalDragoon's Head limb OBB cleanly (horizontal ray above Core).
    let dragoon_combat = sim.frame_combat_snapshot(dragoon_id).unwrap();
    let (head_local, _) = limb_local_bounds(FrameModelKind::RoyalDragoon, LimbSocket::Head);
    let head_world = dragoon_combat.position + dragoon_combat.tilt_rotation() * head_local;
    let shoot_pos = Vec3::new(head_world.x, head_world.y - 1.65, head_world.z + 6.0);
    sim.set_pilot_pose(shoot_pos, 0.0, 0.0);
    sim.step(
        PilotInput {
            fire: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(
        sim.frame_combat_snapshot(dragoon_id)
            .unwrap()
            .limb(LimbSocket::Head)
            .durability
            < 75.0,
        "expected Pilot rifle raycast to hit RoyalDragoon Head OBB"
    );

    let _ = sim.drain_frame_combat_events();
    sim.damage_frame_limb(dragoon_id, LimbSocket::RightArm, 30.0); // partial damage before downing
    sim.damage_frame_limb(dragoon_id, LimbSocket::Core, 500.0);
    let dragoon_combat = sim.frame_combat_snapshot(dragoon_id).unwrap();
    assert!(dragoon_combat.downed);
    let shed_dragoon_right = sim
        .severed_debris()
        .into_iter()
        .find(|d| d.source_frame_id == dragoon_id && d.salvageable_arm == Some(ArmSide::Right))
        .expect("downed Dragoon must shed salvageable RightArm");
    assert_eq!(shed_dragoon_right.origin_kind, FrameModelKind::RoyalDragoon);
    assert_eq!(
        shed_dragoon_right.mounted_weapon,
        Some(FrameWeaponKind::CrownHeavyAutocannon)
    );
    assert!(
        shed_dragoon_right.remaining_armor > 80.0 && shed_dragoon_right.remaining_armor < 110.0,
        "expected shed arm to retain remaining durability, got {}",
        shed_dragoon_right.remaining_armor
    );
}

#[test]
fn healthy_arm_picks_up_dropped_frame_weapon_directly_and_blocks_intact_jettison_or_graft() {
    let mut sim = load_combat_sim();
    let frame_id = sim
        .frames()
        .into_iter()
        .find(|f| f.kind == FrameModelKind::Minuteman)
        .unwrap()
        .id;
    let dragoon_id = sim
        .frames()
        .into_iter()
        .find(|f| f.kind == FrameModelKind::RoyalDragoon)
        .unwrap()
        .id;

    let pickup = sim
        .dropped_frame_weapons()
        .into_iter()
        .find(|w| w.kind == FrameWeaponKind::CrownHeavyAutocannon)
        .expect("courtyard must spawn FrameWeaponPickup_Autocannon");

    // 1. Healthy Minuteman picks up dropped CrownHeavyAutocannon directly without replacing the limb.
    embark_frame(
        &mut sim,
        frame_id,
        Vec3::new(pickup.position.x, 0.05, pickup.position.z - 1.2),
        0.0,
    );
    let arm_before = sim
        .frame_combat_snapshot(frame_id)
        .unwrap()
        .limb(LimbSocket::RightArm);
    let _ = sim.drain_frame_combat_events();
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let c = sim.frame_combat_snapshot(frame_id).unwrap();
    assert_eq!(c.primary_weapon, Some(FrameWeaponKind::CrownHeavyAutocannon));
    assert_eq!(c.limb(LimbSocket::RightArm).origin_kind, arm_before.origin_kind);
    assert!((c.limb(LimbSocket::RightArm).durability - arm_before.durability).abs() < 1e-4);
    assert!(
        sim.dropped_frame_weapons()
            .iter()
            .any(|w| w.kind == FrameWeaponKind::FrameRailMusket)
    );
    assert!(sim.drain_frame_combat_events().iter().any(|e| matches!(
        e,
        FrameCombatEvent::FrameWeaponPickedUp {
            frame_id: id,
            picked_up: FrameWeaponKind::CrownHeavyAutocannon,
            dropped: Some(FrameWeaponKind::FrameRailMusket),
        } if *id == frame_id
    )));

    // 2. Manual jettison of intact arms (both Right and Left) is blocked.
    for side in [ArmSide::Right, ArmSide::Left] {
        let _ = sim.drain_frame_combat_events();
        sim.step(
            PilotInput {
                jettison_arm: Some(side),
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        assert!(
            !sim.frame_combat_snapshot(frame_id)
                .unwrap()
                .limb(side.socket())
                .severed
        );
        assert!(sim.drain_frame_combat_events().iter().any(|e| matches!(
            e,
            FrameCombatEvent::ArmJettisonBlocked {
                frame_id: id,
                side: s,
            } if *id == frame_id && *s == side
        )));
    }

    // 3. Field Grafting over undamaged arms (both Right and Left) is blocked and edge-triggered.
    sim.damage_frame_limb(dragoon_id, LimbSocket::Core, 500.0);
    settle(&mut sim, 90);
    for side in [ArmSide::Right, ArmSide::Left] {
        let debris = sim
            .severed_debris()
            .into_iter()
            .find(|d| d.source_frame_id == dragoon_id && d.salvageable_arm == Some(side))
            .expect("downed Dragoon arm debris");
        sim.set_frame_pose(frame_id, Vec3::new(debris.position.x, 0.05, debris.position.z), 0.0);
        let _ = sim.drain_frame_combat_events();
        for _ in 0..5 {
            sim.step(
                PilotInput {
                    graft: true,
                    ..PilotInput::default()
                },
                FIXED_DT,
            );
        }
        assert_eq!(sim.frame_combat_snapshot(frame_id).unwrap().active_graft, None);
        let blocked_count = sim
            .drain_frame_combat_events()
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    FrameCombatEvent::FieldGraftBlockedIntactArm {
                        frame_id: id,
                        side: s,
                    } if *id == frame_id && *s == side
                )
            })
            .count();
        assert_eq!(blocked_count, 1, "blocked graft event must be edge-triggered for {side:?}");
        // Release graft before testing next side.
        sim.step(PilotInput::default(), FIXED_DT);
    }
}

#[test]
fn damaged_or_destroyed_shoulder_socket_field_grafts_severed_arm_in_1_5s_adopting_origin_armor_and_gear()
{
    let mut sim = load_combat_sim();
    let frame_id = sim
        .frames()
        .into_iter()
        .find(|f| f.kind == FrameModelKind::Minuteman)
        .unwrap()
        .id;
    let dragoon_id = sim
        .frames()
        .into_iter()
        .find(|f| f.kind == FrameModelKind::RoyalDragoon)
        .unwrap()
        .id;

    // Damage Dragoon's RightArm (70 dmg with 50% pauldron absorption -> 75.0 remaining) & LeftArm (40 -> 90.0), then down it.
    sim.damage_frame_limb(dragoon_id, LimbSocket::RightArm, 70.0);
    sim.damage_frame_limb(dragoon_id, LimbSocket::LeftArm, 40.0);
    sim.damage_frame_limb(dragoon_id, LimbSocket::Core, 500.0);
    settle(&mut sim, 90);
    let dragoon_right_debris = sim
        .severed_debris()
        .into_iter()
        .find(|d| d.source_frame_id == dragoon_id && d.salvageable_arm == Some(ArmSide::Right))
        .expect("downed Dragoon right arm debris");
    assert!((dragoon_right_debris.remaining_armor - 75.0).abs() < 1e-2);

    // Embark Minuteman and sever its RightArm completely (spawning hazard + dropping Rail-Musket).
    embark_frame(&mut sim, frame_id, Vec3::new(-5.5, 0.05, 2.5), 0.0);
    sim.damage_frame_limb(frame_id, LimbSocket::RightArm, 300.0);
    assert!(
        sim.frame_combat_snapshot(frame_id)
            .unwrap()
            .limb(LimbSocket::RightArm)
            .severed
    );
    assert!(
        sim.socket_hazards()
            .iter()
            .any(|h| h.frame_id == frame_id && h.socket == LimbSocket::RightArm)
    );

    // Move next to Dragoon's severed RightArm debris.
    sim.set_frame_pose(
        frame_id,
        Vec3::new(
            dragoon_right_debris.position.x,
            0.05,
            dragoon_right_debris.position.z + 1.4,
        ),
        0.0,
    );

    // Hold graft for 0.5s then release -> must start and then cancel cleanly.
    let _ = sim.drain_frame_combat_events();
    for _ in 0..30 {
        sim.step(
            PilotInput {
                graft: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    assert!(sim.frame_combat_snapshot(frame_id).unwrap().active_graft.is_some());
    assert!(sim.drain_frame_combat_events().iter().any(|e| matches!(
        e,
        FrameCombatEvent::FieldGraftStarted {
            frame_id: id,
            side: ArmSide::Right,
            ..
        } if *id == frame_id
    )));
    sim.step(PilotInput::default(), FIXED_DT);
    assert_eq!(sim.frame_combat_snapshot(frame_id).unwrap().active_graft, None);

    // Hold graft for 84 ticks (1.40s < 1.50s) -> must still be incomplete, then 11 more ticks completes it.
    let _ = sim.drain_frame_combat_events();
    for _ in 0..84 {
        sim.step(
            PilotInput {
                graft: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    assert!(
        sim.frame_combat_snapshot(frame_id)
            .unwrap()
            .active_graft
            .is_some(),
        "Field Grafting must not finish before ~1.5s"
    );
    for _ in 0..11 {
        sim.step(
            PilotInput {
                graft: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    let after = sim.frame_combat_snapshot(frame_id).unwrap();
    assert_eq!(after.active_graft, None);
    let right_arm = after.limb(LimbSocket::RightArm);
    assert!(!right_arm.severed);
    assert_eq!(right_arm.origin_kind, FrameModelKind::RoyalDragoon);
    assert!((right_arm.durability - 75.0).abs() < 1e-2);
    assert_eq!(
        after.primary_weapon,
        Some(FrameWeaponKind::CrownHeavyAutocannon)
    );
    assert!(
        !sim.severed_debris()
            .iter()
            .any(|d| d.id == dragoon_right_debris.id),
        "consumed debris must be removed from world"
    );
    assert!(
        !sim.socket_hazards()
            .iter()
            .any(|h| h.frame_id == frame_id && h.socket == LimbSocket::RightArm),
        "grafting must clear spark/smoke hazard on repaired shoulder socket"
    );
    assert!(sim.drain_frame_combat_events().iter().any(|e| matches!(
        e,
        FrameCombatEvent::FieldGraftCompleted {
            frame_id: id,
            side: ArmSide::Right,
            origin_kind: FrameModelKind::RoyalDragoon,
            weapon: Some(FrameWeaponKind::CrownHeavyAutocannon),
            ..
        } if *id == frame_id
    )));

    // Damaged (non-severed) LeftArm socket also accepts a severed Dragoon LeftArm via 1.5s graft.
    sim.damage_frame_limb(frame_id, LimbSocket::LeftArm, 40.0);
    let dragoon_left_debris = sim
        .severed_debris()
        .into_iter()
        .find(|d| d.source_frame_id == dragoon_id && d.salvageable_arm == Some(ArmSide::Left))
        .expect("downed Dragoon left arm debris");
    sim.set_frame_pose(
        frame_id,
        Vec3::new(
            dragoon_left_debris.position.x,
            0.05,
            dragoon_left_debris.position.z + 1.4,
        ),
        0.0,
    );
    for _ in 0..95 {
        sim.step(
            PilotInput {
                graft: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    let after_left = sim.frame_combat_snapshot(frame_id).unwrap();
    assert_eq!(
        after_left.limb(LimbSocket::LeftArm).origin_kind,
        FrameModelKind::RoyalDragoon
    );
    assert!(
        (after_left.limb(LimbSocket::LeftArm).durability - 90.0).abs() < 1e-2,
        "expected grafted LeftArm to adopt remaining armor 90.0, got {}",
        after_left.limb(LimbSocket::LeftArm).durability
    );
    assert!(after_left.has_offhand_shield);
}
