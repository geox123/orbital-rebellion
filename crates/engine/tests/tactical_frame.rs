use std::path::PathBuf;

use glam::Vec3;
use orbital_rebellion_engine::{
    CameraMode, ChassisPowerState, FIXED_DT, FrameEvent, FrameModelKind, FramePrototype,
    FrameTuning, HeadlessSimulation, LanternCoreId, PilotInput, PilotTuning, SectorScene,
};

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(rel)
}

fn load_frame_sim() -> HeadlessSimulation {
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

#[test]
fn loads_both_7m_rigged_prototypes_and_courtyard_frame_spawns() {
    let minuteman = FramePrototype::load_glb(
        FrameModelKind::Minuteman,
        repo_path(FrameModelKind::Minuteman.default_glb_path()),
    )
    .expect("minuteman_7m_rigged.glb must load");
    let dragoon = FramePrototype::load_glb(
        FrameModelKind::RoyalDragoon,
        repo_path(FrameModelKind::RoyalDragoon.default_glb_path()),
    )
    .expect("royal_dragoon_7m_rigged.glb must load");

    for (name, proto) in [("minuteman", &minuteman), ("royal_dragoon", &dragoon)] {
        let h = proto.height();
        assert!(
            (6.8..=7.2).contains(&h),
            "expected {name} height ~7.0m, got {h}"
        );
        assert!(
            proto.bounds_min.y.abs() < 0.05,
            "expected {name} feet near y=0, got {}",
            proto.bounds_min.y
        );
        assert!(
            proto.joint_names.len() >= 20,
            "expected {name} rigged skeleton joints >= 20, got {}",
            proto.joint_names.len()
        );
        assert!(
            proto.mesh.vertices.len() > 1000 && !proto.mesh.indices.is_empty(),
            "expected valid mesh geometry for {name}"
        );
        // Sampled baseColorTexture should populate varied non-white linear colors.
        let has_varied_color = proto
            .mesh
            .vertices
            .iter()
            .any(|v| (v.color[0] - v.color[2]).abs() > 0.02 || v.color[0] < 0.9);
        assert!(
            has_varied_color,
            "expected {name} vertex colors sampled from embedded baseColorTexture"
        );
    }

    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    assert_eq!(
        scene.frame_spawns.len(),
        3,
        "expected 3 courtyard frame spawns"
    );
    assert_eq!(scene.frame_spawns[2].kind, FrameModelKind::IronwallSapper);
    assert!(
        scene
            .frame_spawns
            .iter()
            .any(|f| f.kind == FrameModelKind::Minuteman)
    );
    assert!(
        scene
            .frame_spawns
            .iter()
            .any(|f| f.kind == FrameModelKind::RoyalDragoon)
    );
    assert!(
        scene.target_dummies.len() >= 3,
        "courtyard must retain knee-height Infantry scale target dummies"
    );
}

#[test]
fn empty_chassis_refuses_operation_until_lantern_core_slots_and_boots() {
    let mut sim = load_frame_sim();
    let frames = sim.frames();
    assert_eq!(frames.len(), 3);
    let minuteman = frames
        .iter()
        .find(|f| f.kind == FrameModelKind::Minuteman)
        .copied()
        .expect("Minuteman frame exists");
    let dragoon = frames
        .iter()
        .find(|f| f.kind == FrameModelKind::RoyalDragoon)
        .copied()
        .expect("RoyalDragoon frame exists");

    assert_eq!(minuteman.power, ChassisPowerState::Inert);
    assert_eq!(dragoon.power, ChassisPowerState::Inert);

    // Strip the Pilot's Lantern Core: attempting to operate an empty Chassis must be refused.
    sim.set_pilot_has_core(None);
    sim.set_pilot_pose(minuteman.position + Vec3::new(0.0, 0.05, 2.2), 0.0, 0.0);
    settle(&mut sim, 4);
    assert!(sim.nearby_frame().is_some_and(|f| f.id == minuteman.id));

    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.snapshot().active_frame_id, None);
    assert_eq!(
        sim.frames().iter().find(|f| f.id == minuteman.id).unwrap().power,
        ChassisPowerState::Inert
    );
    assert!(sim.drain_frame_events().iter().any(|e| matches!(
        e,
        FrameEvent::BootRefusedNoCore {
            frame_id,
            kind: FrameModelKind::Minuteman,
        } if *frame_id == minuteman.id
    )));

    // Restore the Lantern Core: pressing interact slots the Core, boots the Chassis, and embarks.
    let core = LanternCoreId(42);
    sim.set_pilot_has_core(Some(core));
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let evs = sim.drain_frame_events();
    assert!(evs.iter().any(|e| matches!(
        e,
        FrameEvent::CoreSlotted { frame_id, core: c, kind: FrameModelKind::Minuteman }
            if *frame_id == minuteman.id && *c == core
    )));
    assert!(evs.iter().any(|e| matches!(
        e,
        FrameEvent::PilotEmbarked { frame_id, kind: FrameModelKind::Minuteman }
            if *frame_id == minuteman.id
    )));
    let snap = sim.snapshot();
    assert_eq!(snap.active_frame_id, Some(minuteman.id));
    assert!(!snap.has_lantern_core);
    assert_eq!(
        sim.active_frame().unwrap().power,
        ChassisPowerState::Powered { core }
    );

    // Eject leaves the Core docked (powered standby), then extracting transfers it to the Royal Dragoon.
    sim.step(
        PilotInput {
            eject: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.snapshot().active_frame_id, None);
    assert_eq!(
        sim.frames().iter().find(|f| f.id == minuteman.id).unwrap().power,
        ChassisPowerState::Powered { core }
    );

    sim.set_pilot_pose(minuteman.position + Vec3::new(0.0, 0.05, 2.2), 0.0, 0.0);
    settle(&mut sim, 2);
    sim.step(
        PilotInput {
            extract_core: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(sim.snapshot().has_lantern_core);
    assert_eq!(
        sim.frames().iter().find(|f| f.id == minuteman.id).unwrap().power,
        ChassisPowerState::Inert
    );
    assert!(sim.drain_frame_events().iter().any(|e| matches!(
        e,
        FrameEvent::CoreExtracted { frame_id, core: c } if *frame_id == minuteman.id && *c == core
    )));

    // Slot the same Core into the Royal Dragoon Chassis.
    sim.set_pilot_pose(dragoon.position + Vec3::new(0.0, 0.05, 2.2), 0.0, 0.0);
    settle(&mut sim, 2);
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.snapshot().active_frame_id, Some(dragoon.id));
    assert_eq!(
        sim.active_frame().unwrap().power,
        ChassisPowerState::Powered { core }
    );
}

#[test]
fn powered_frame_walks_boost_dashes_thruster_hops_and_ejects_pilot_upward() {
    let mut sim = load_frame_sim();
    let frame_id = sim
        .frames()
        .iter()
        .find(|f| f.kind == FrameModelKind::Minuteman)
        .unwrap()
        .id;

    // Place Frame on open central-west courtyard facing north (-Z).
    sim.set_frame_pose(frame_id, Vec3::new(-4.0, 0.05, 8.0), 0.0);
    sim.set_pilot_pose(Vec3::new(-4.0, 0.05, 10.2), 0.0, 0.0);
    settle(&mut sim, 5);
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.snapshot().active_frame_id, Some(frame_id));
    settle(&mut sim, 10);

    // 1. Walk forward (-Z).
    let start_pos = sim.active_frame().unwrap().position;
    for _ in 0..30 {
        sim.step(
            PilotInput {
                move_forward: 1.0,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    let walked_pos = sim.active_frame().unwrap().position;
    assert!(
        walked_pos.z < start_pos.z - 2.0,
        "expected Frame to walk north (-Z): start={start_pos}, walked={walked_pos}"
    );

    // 2. Horizontal boost-dash (sprint input inside Frame).
    let _ = sim.drain_frame_events();
    sim.step(
        PilotInput {
            move_forward: 1.0,
            sprint: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let dashing = sim.active_frame().unwrap();
    assert!(
        dashing.dash_remaining > 0.0 && dashing.dash_cooldown > 0.0,
        "expected active boost-dash timers"
    );
    assert!(
        dashing.velocity.z < -12.0,
        "expected rapid horizontal boost-dash velocity, got {:?}",
        dashing.velocity
    );
    assert!(
        sim.drain_frame_events()
            .iter()
            .any(|e| matches!(e, FrameEvent::BoostDashed { frame_id: id } if *id == frame_id))
    );

    // 3. Thruster hop upward.
    let pre_hop_y = sim.active_frame().unwrap().position.y;
    sim.step(
        PilotInput {
            jump: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(
        sim.drain_frame_events()
            .iter()
            .any(|e| matches!(e, FrameEvent::ThrusterHopped { frame_id: id } if *id == frame_id))
    );
    let mut peak_y = pre_hop_y;
    for _ in 0..25 {
        sim.step(PilotInput::default(), FIXED_DT);
        peak_y = peak_y.max(sim.active_frame().unwrap().position.y);
    }
    assert!(
        peak_y > pre_hop_y + 1.0,
        "expected thruster hop to lift Frame >1.0m: pre={pre_hop_y}, peak={peak_y}"
    );

    // 4. Eject mid-hop launches Pilot upward clear of the 7m Chassis AND Frame settles back to ground.
    let frame_before_eject = sim.active_frame().unwrap().position;
    let _ = sim.drain_frame_events();
    sim.step(
        PilotInput {
            eject: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let ejected_snap = sim.snapshot();
    assert_eq!(ejected_snap.active_frame_id, None);
    assert!(
        ejected_snap.position.y >= frame_before_eject.y + 5.5,
        "expected Pilot launched near top of Chassis, got y={}",
        ejected_snap.position.y
    );
    assert!(
        ejected_snap.velocity.y > 10.0,
        "expected strong upward eject velocity, got {:?}",
        ejected_snap.velocity
    );
    assert!(
        sim.drain_frame_events()
            .iter()
            .any(|e| matches!(e, FrameEvent::PilotEjected { frame_id: id, .. } if *id == frame_id))
    );
    // [V] while on foot must NOT toggle camera_mode.
    let cam_before = sim.snapshot().camera_mode;
    sim.step(
        PilotInput {
            toggle_camera: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.snapshot().camera_mode, cam_before);
    // Unoccupied Frame settles cleanly back to courtyard floor.
    for _ in 0..90 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let settled_frame = sim.frames().into_iter().find(|f| f.id == frame_id).unwrap();
    assert!(
        settled_frame.grounded && settled_frame.position.y < 0.25,
        "expected ejected Frame to land cleanly, got y={} grounded={}",
        settled_frame.position.y,
        settled_frame.grounded
    );
    // Reloading scene while Core is docked in an unoccupied Frame returns the Core to the Pilot.
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    sim.reload_scene(&scene);
    assert!(
        sim.snapshot().has_lantern_core,
        "reload_scene must return docked Lantern Core from unoccupied Frame to Pilot"
    );
}

#[test]
fn camera_v_toggle_clamps_3p_chase_ignores_infantry_converges_aim_and_tracks_hull_damage() {
    let mut sim = load_frame_sim();
    let frame_id = sim
        .frames()
        .iter()
        .find(|f| f.kind == FrameModelKind::Minuteman)
        .unwrap()
        .id;

    // Position Frame near south perimeter wall (WallSouth inner face at z = +20.0) facing north (-Z).
    sim.set_frame_pose(frame_id, Vec3::new(0.0, 0.05, 17.5), 0.0);
    sim.set_pilot_pose(Vec3::new(0.0, 0.05, 15.2), 0.0, 0.0);
    settle(&mut sim, 4);
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.snapshot().camera_mode, CameraMode::ThirdPersonChase);

    // The chase boom must clamp inside WallSouth (z < 20.0).
    let clamped_cam = sim
        .compute_frame_camera(frame_id, 0.0, 0.0, CameraMode::ThirdPersonChase)
        .unwrap();
    assert!(clamped_cam.clamped, "expected 3P chase camera to clamp against WallSouth");
    assert!(
        clamped_cam.position.z < 20.0,
        "expected clamped camera inside courtyard wall (z<20.0), got {}",
        clamped_cam.position.z
    );

    // Open courtyard with TargetDummy_WellNorth directly along the rear 3P chase boom (behind Frame).
    let north_dummy = sim
        .dummies()
        .into_iter()
        .find(|d| d.name == "TargetDummy_WellNorth")
        .unwrap();
    sim.set_frame_pose(frame_id, north_dummy.position + Vec3::new(2.2, 0.0, -4.0), 0.0);
    let open_cam = sim
        .compute_frame_camera(frame_id, 0.0, -0.1, CameraMode::ThirdPersonChase)
        .unwrap();
    assert!(
        !open_cam.clamped,
        "expected 3P chase camera to ignore Infantry/target dummies directly in the rear chase boom"
    );

    // Frame parked right beside WallEast (x = +20.0): shoulder offset (+2.2m right) must clamp inside wall.
    sim.set_frame_pose(frame_id, Vec3::new(18.9, 0.05, 8.0), 0.0);
    let shoulder_cam = sim
        .compute_frame_camera(frame_id, 0.0, 0.0, CameraMode::ThirdPersonChase)
        .unwrap();
    assert!(
        shoulder_cam.clamped,
        "expected right-shoulder offset sweep to clamp against WallEast"
    );
    assert!(
        shoulder_cam.position.x < 20.0,
        "expected clamped shoulder camera inside WallEast (x<20.0), got {}",
        shoulder_cam.position.x
    );

    // Open-sky aim convergence check.
    sim.set_frame_pose(frame_id, Vec3::new(-4.0, 0.05, 4.0), 0.0);
    let aim_cam = sim
        .compute_frame_camera(frame_id, 0.0, -0.08, CameraMode::ThirdPersonChase)
        .unwrap();
    let to_aim = (aim_cam.aim_point - aim_cam.weapon_muzzle).normalize();
    assert!(
        aim_cam.weapon_aim_dir.dot(to_aim) > 0.999,
        "expected weapon muzzle aim line to converge on center-reticle aim_point"
    );

    // [V] toggles smoothly between 3P Chase and 1P Cockpit.
    sim.step(
        PilotInput {
            toggle_camera: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.snapshot().camera_mode, CameraMode::FirstPersonCockpit);
    let cockpit_cam = sim
        .compute_frame_camera(frame_id, 0.0, 0.0, CameraMode::FirstPersonCockpit)
        .unwrap();
    assert!(!cockpit_cam.clamped);
    let frame_pos = sim.active_frame().unwrap().position;
    assert!(
        (cockpit_cam.position.y - (frame_pos.y + 5.45)).abs() < 0.05,
        "expected cockpit camera at eye height 5.45m, got {}",
        cockpit_cam.position.y
    );

    sim.step(
        PilotInput {
            toggle_camera: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.snapshot().camera_mode, CameraMode::ThirdPersonChase);

    // Hull damage updates damage ratio and flags critical eject warning at <=25% hull (100 / 400).
    let _ = sim.drain_frame_events();
    sim.damage_frame(frame_id, 200.0);
    let half = sim.active_frame().unwrap();
    assert!((half.hull_damage_ratio - 0.5).abs() < 1e-3);
    assert!(!half.critical_eject_warning);

    sim.damage_frame(frame_id, 120.0);
    let crit = sim.active_frame().unwrap();
    assert!(crit.hull_damage_ratio >= 0.75);
    assert!(crit.critical_eject_warning);
    assert!(sim.drain_frame_events().iter().any(|e| matches!(
        e,
        FrameEvent::HullDamaged {
            frame_id: id,
            critical: true,
            ..
        } if *id == frame_id
    )));
}
