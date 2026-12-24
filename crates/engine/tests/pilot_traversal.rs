use std::path::PathBuf;

use glam::Vec3;
use orbital_rebellion_engine::{
    FIXED_DT, GrappleAnchorKind, HeadlessSimulation, PilotInput, PilotTuning, SectorScene,
    TraversalState,
};

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(rel)
}

fn load_sim() -> HeadlessSimulation {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    let tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    HeadlessSimulation::new(&scene, tuning)
}

fn settle(sim: &mut HeadlessSimulation, ticks: u32) {
    for _ in 0..ticks {
        sim.step(PilotInput::default(), FIXED_DT);
    }
}

#[test]
fn sliding_preserves_sprint_momentum_on_flat_and_sloped_ramp() {
    // 1. Flat courtyard sprint -> slide.
    let mut flat_sim = load_sim();
    let tuning = flat_sim.tuning().clone();
    flat_sim.set_pilot_pose(Vec3::new(-11.4, 0.05, 10.0), 0.0, 0.0);
    settle(&mut flat_sim, 20);
    for _ in 0..20 {
        flat_sim.step(
            PilotInput {
                move_forward: 1.0,
                sprint: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }

    let slide_start = flat_sim.snapshot().position;
    let mut peak_horiz_speed = 0.0_f32;
    let mut saw_sliding = false;
    let mut min_eye_offset = f32::MAX;
    for _ in 0..24 {
        flat_sim.step(
            PilotInput {
                move_forward: 1.0,
                crouch: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        let snap = flat_sim.snapshot();
        if snap.traversal == TraversalState::Sliding {
            saw_sliding = true;
        }
        let horiz_speed = Vec3::new(snap.velocity.x, 0.0, snap.velocity.z).length();
        peak_horiz_speed = peak_horiz_speed.max(horiz_speed);
        min_eye_offset = min_eye_offset.min((snap.eye_position - snap.position).y);
    }
    let flat_end = flat_sim.snapshot();
    let flat_dist = (flat_end.position - slide_start).length();
    let flat_end_speed = Vec3::new(flat_end.velocity.x, 0.0, flat_end.velocity.z).length();

    assert!(saw_sliding, "expected Pilot to enter TraversalState::Sliding");
    assert!(
        min_eye_offset < 1.20,
        "expected lowered camera eye offset while sliding, got {min_eye_offset:.2}m"
    );
    assert!(
        peak_horiz_speed > tuning.sprint_speed,
        "expected slide boost above sprint_speed ({:.2}), got {peak_horiz_speed:.2}",
        tuning.sprint_speed
    );
    assert!(
        flat_dist > 3.6,
        "expected flat slide to cover >3.6m in 0.4s, got {flat_dist:.2}m"
    );

    // 2. Downhill BalconyRamp sprint -> slide preserves/gains speed over flat slide.
    let mut slope_sim = load_sim();
    slope_sim.set_pilot_pose(Vec3::new(14.6, 3.55, -1.8), std::f32::consts::PI, 0.0);
    settle(&mut slope_sim, 20);
    for _ in 0..6 {
        slope_sim.step(
            PilotInput {
                move_forward: 1.0,
                sprint: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    for _ in 0..24 {
        slope_sim.step(
            PilotInput {
                move_forward: 1.0,
                crouch: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    let slope_end = slope_sim.snapshot();
    let slope_end_speed = Vec3::new(slope_end.velocity.x, 0.0, slope_end.velocity.z).length();
    assert!(
        slope_end_speed > flat_end_speed,
        "expected downhill slide horizontal speed ({slope_end_speed:.2}) > flat slide horizontal speed ({flat_end_speed:.2})"
    );
}

#[test]
fn wall_run_projects_velocity_rolls_camera_kicks_off_and_chains_to_opposite_wall() {
    let mut sim = load_sim();
    // Near WallWest inner face (x = -20.0), angled slightly toward the wall and north (-Z).
    sim.set_pilot_pose(Vec3::new(-19.25, 0.05, -2.0), 0.18, 0.0);
    settle(&mut sim, 15);

    // Sprint-jump into wall-run along WallWest.
    sim.step(
        PilotInput {
            move_forward: 1.0,
            sprint: true,
            jump: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let mut entered_west = None;
    for _ in 0..25 {
        sim.step(
            PilotInput {
                move_forward: 1.0,
                sprint: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        let snap = sim.snapshot();
        if let TraversalState::WallRunning { wall_normal } = snap.traversal
            && wall_normal.x > 0.9
        {
            entered_west = Some(snap);
        }
    }
    let west = entered_west.expect("expected Pilot to wall-run along WallWest (normal.x > 0.9)");
    assert!(
        west.velocity.z < -7.5 && west.velocity.x.abs() < 1.0,
        "expected velocity projected along WallWest (-Z), got {:?}",
        west.velocity
    );
    assert!(
        west.position.y > 0.4,
        "expected wall-run to sustain height > 0.4m, got y={:.2}",
        west.position.y
    );
    assert!(
        west.roll > 0.05,
        "expected positive camera roll tilting away from left WallWest, got {:.3}",
        west.roll
    );

    // Wall-kick off WallWest toward FoundryAlleyWall (x = -14.9).
    sim.step(
        PilotInput {
            move_forward: 1.0,
            sprint: true,
            jump: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let kicked = sim.snapshot();
    assert_eq!(kicked.traversal, TraversalState::Airborne);
    assert!(
        kicked.velocity.x > 5.0 && kicked.velocity.y > 5.0,
        "expected wall-kick launch (+X, +Y), got {:?}",
        kicked.velocity
    );

    // Ride kick momentum across the 5.1m alley and chain onto FoundryAlleyWall (normal.x < -0.9).
    let mut entered_east = None;
    for _ in 0..65 {
        sim.step(
            PilotInput {
                move_forward: 1.0,
                sprint: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        let snap = sim.snapshot();
        if let TraversalState::WallRunning { wall_normal } = snap.traversal
            && wall_normal.x < -0.9
        {
            entered_east = Some(snap);
        }
    }
    let east = entered_east
        .expect("expected Pilot to chain wall-run onto FoundryAlleyWall (normal.x < -0.9)");
    assert!(
        east.roll < -0.05,
        "expected opposite negative camera roll tilting away from right FoundryAlleyWall, got {:.3}",
        east.roll
    );
}

#[test]
fn double_jump_and_ledge_mantle_clear_cover_wall_and_second_story_balcony() {
    // 1. Waist-high dry-stone cover wall (CoverWallWest at z = -2.5, cap top y = 1.33m).
    let mut wall_sim = load_sim();
    wall_sim.set_pilot_pose(Vec3::new(-7.8, 0.05, -0.8), 0.0, 0.0);
    settle(&mut wall_sim, 15);
    wall_sim.step(
        PilotInput {
            move_forward: 1.0,
            jump: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let mut saw_cover_mantle = false;
    let mut landed_atop_cover = None;
    for _ in 0..45 {
        let move_forward = if saw_cover_mantle { 0.0 } else { 1.0 };
        wall_sim.step(
            PilotInput {
                move_forward,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        let snap = wall_sim.snapshot();
        if snap.traversal == TraversalState::Mantling {
            saw_cover_mantle = true;
        } else if saw_cover_mantle && snap.grounded && snap.position.y >= 1.30 {
            landed_atop_cover = Some(snap);
            break;
        }
    }
    assert!(saw_cover_mantle, "expected Pilot to mantle onto CoverWallWest");
    let atop_cover = landed_atop_cover
        .expect("expected Pilot to finish mantle grounded atop CoverWallWest (y >= 1.30)");
    assert!(atop_cover.position.y >= 1.30 && atop_cover.grounded);

    // 2. Second-story OakBalconyDeck (x >= 13.0, y = 3.50m) via open breach south of BalconyPost_13_7 (z = -6.21).
    let mut balc_sim = load_sim();
    balc_sim.set_pilot_pose(Vec3::new(10.6, 0.05, -6.21), -std::f32::consts::FRAC_PI_2, 0.0);
    settle(&mut balc_sim, 15);

    let mut saw_double_jump_consumed = false;
    let mut saw_mantling = false;
    for tick in 0..80 {
        let jump = tick == 0 || tick == 18;
        balc_sim.step(
            PilotInput {
                move_forward: 1.0,
                jump,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        let snap = balc_sim.snapshot();
        if !snap.double_jump_available && !snap.grounded {
            saw_double_jump_consumed = true;
        }
        if snap.traversal == TraversalState::Mantling {
            saw_mantling = true;
        }
    }
    let atop_balcony = balc_sim.snapshot();
    assert!(
        saw_double_jump_consumed,
        "expected airborne double-jump charge to be consumed"
    );
    assert!(
        saw_mantling,
        "expected Pilot to engage ledge mantle onto OakBalconyDeck"
    );
    assert!(
        atop_balcony.position.y >= 3.45
            && atop_balcony.position.x >= 13.1
            && atop_balcony.grounded,
        "expected Pilot grounded atop OakBalconyDeck (x>=13.1, y>=3.45), got {:?}",
        atop_balcony
    );
}

fn aim_yaw_pitch(from: Vec3, to: Vec3) -> (f32, f32) {
    let dir = (to - from).normalize();
    let yaw = (-dir.x).atan2(-dir.z);
    let pitch = dir.y.clamp(-0.99, 0.99).asin();
    (yaw, pitch)
}

#[test]
fn coastal_watchtower_ledges_accept_grapples_from_the_terrace() {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/coastal_star_fort.glb")).unwrap();
    let tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning);
    let mut count = 0;
    for anchor in &scene.grapple_anchors {
        if anchor.kind != GrappleAnchorKind::Ledge {
            continue;
        }
        count += 1;
        let target = anchor.position;
        let start = (target * 0.5).with_y(0.05);
        let (yaw, pitch) = aim_yaw_pitch(start + Vec3::Y * sim.tuning().eye_height, target);
        sim.set_pilot_pose(start, yaw, pitch);
        settle(&mut sim, 10);
        sim.step(
            PilotInput {
                grapple: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        assert_eq!(
            sim.snapshot().grapple_target,
            Some(target),
            "{}",
            anchor.name
        );
        for _ in 0..90 {
            if sim.snapshot().grapple_target.is_none() {
                break;
            }
            sim.step(PilotInput::default(), FIXED_DT);
        }
        let snap = sim.snapshot();
        assert!(snap.grapple_target.is_none());
        assert!(snap.position.distance(target) < 2.2, "{}", anchor.name);
    }
    assert_eq!(count, 4);
}

#[test]
fn grapple_latches_valid_anchors_and_reels_pilot_to_perches_and_frame_hatch() {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    let tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    for required in [
        GrappleAnchorKind::Rooftop,
        GrappleAnchorKind::Balcony,
        GrappleAnchorKind::Chimney,
        GrappleAnchorKind::TacticalFrameHatch,
    ] {
        assert!(
            scene.grapple_anchors.iter().any(|a| a.kind == required),
            "expected grapple anchor of kind {required:?}"
        );
    }

    let mut sim = HeadlessSimulation::new(&scene, tuning);
    // 1. Aim away (due south) -> grapple must not latch.
    sim.set_pilot_pose(Vec3::new(0.0, 0.05, 8.0), std::f32::consts::PI, -0.3);
    settle(&mut sim, 10);
    assert!(sim.best_grapple_candidate().is_none());
    sim.step(
        PilotInput {
            grapple: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(sim.snapshot().grapple_target.is_none());

    // 2. Grapple up to FoundryChimney perch from the open south mouth of the Foundry Alley.
    let chimney = scene
        .grapple_anchors
        .iter()
        .find(|a| a.kind == GrappleAnchorKind::Chimney)
        .unwrap()
        .position;
    let start_west = Vec3::new(-17.0, 0.05, -4.0);
    let (yaw, pitch) = aim_yaw_pitch(start_west + Vec3::Y * 1.65, chimney);
    sim.set_pilot_pose(start_west, yaw, pitch);
    settle(&mut sim, 10);
    sim.step(
        PilotInput {
            grapple: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let latched_roof = sim.snapshot();
    assert!(
        matches!(
            latched_roof.traversal,
            TraversalState::Grappling {
                kind: GrappleAnchorKind::Chimney,
                ..
            }
        ),
        "expected Grappling to FoundryChimney, got {:?}",
        latched_roof.traversal
    );
    let mut roof_peak = latched_roof.position;
    let mut detached = false;
    for _ in 0..120 {
        sim.step(PilotInput::default(), FIXED_DT);
        let snap = sim.snapshot();
        if snap.position.y >= roof_peak.y {
            roof_peak = snap.position;
        }
        if snap.grapple_target.is_none() {
            detached = true;
            break;
        }
    }
    assert!(detached, "expected grapple to detach cleanly at FoundryChimney");
    assert!(
        roof_peak.y >= 8.0 && (roof_peak - chimney).length() < 2.2,
        "expected Pilot reeled to FoundryChimney (~{chimney:?}), got {roof_peak:?}"
    );

    // 2b. Verify Balcony and Rooftop anchor kinds also latch and reel cleanly.
    let balcony = scene
        .grapple_anchors
        .iter()
        .find(|a| a.kind == GrappleAnchorKind::Balcony)
        .unwrap()
        .position;
    let start_balc = Vec3::new(8.0, 0.05, -6.21);
    let (yaw, pitch) = aim_yaw_pitch(start_balc + Vec3::Y * 1.65, balcony);
    sim.set_pilot_pose(start_balc, yaw, pitch);
    settle(&mut sim, 10);
    sim.step(
        PilotInput {
            grapple: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(
        matches!(
            sim.snapshot().traversal,
            TraversalState::Grappling {
                kind: GrappleAnchorKind::Balcony,
                ..
            }
        ),
        "expected Grappling to Anchor_OakBalcony, got {:?}",
        sim.snapshot().traversal
    );
    let rooftop = scene
        .grapple_anchors
        .iter()
        .find(|a| a.kind == GrappleAnchorKind::Rooftop)
        .unwrap()
        .position;
    let start_roof = Vec3::new(-6.0, 0.05, -16.5);
    let (yaw, pitch) = aim_yaw_pitch(start_roof + Vec3::Y * 1.65, rooftop);
    sim.set_pilot_pose(start_roof, yaw, pitch);
    settle(&mut sim, 10);
    assert!(
        matches!(
            sim.best_grapple_candidate().map(|a| a.kind),
            Some(GrappleAnchorKind::Rooftop)
        ),
        "expected Anchor_FoundryRooftop targetable from clear north courtyard sightline"
    );

    // 3. Grapple onto inert 7m Tactical Frame boarding hatch deck.
    let hatch = scene
        .grapple_anchors
        .iter()
        .find(|a| a.kind == GrappleAnchorKind::TacticalFrameHatch)
        .unwrap()
        .position;
    let start_hatch = Vec3::new(10.5, 0.05, -5.5);
    let (yaw, pitch) = aim_yaw_pitch(start_hatch + Vec3::Y * 1.65, hatch);
    sim.set_pilot_pose(start_hatch, yaw, pitch);
    settle(&mut sim, 10);
    sim.step(
        PilotInput {
            grapple: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let latched_hatch = sim.snapshot();
    assert!(
        matches!(
            latched_hatch.traversal,
            TraversalState::Grappling {
                kind: GrappleAnchorKind::TacticalFrameHatch,
                ..
            }
        ),
        "expected Grappling to TacticalFrameHatch, got {:?}",
        latched_hatch.traversal
    );
    let mut hatch_peak = latched_hatch.position;
    let mut hatch_detached = false;
    for _ in 0..90 {
        sim.step(PilotInput::default(), FIXED_DT);
        let snap = sim.snapshot();
        if snap.position.y >= hatch_peak.y {
            hatch_peak = snap.position;
        }
        if snap.grapple_target.is_none() {
            hatch_detached = true;
            break;
        }
    }
    assert!(hatch_detached, "expected grapple to detach cleanly at Frame hatch");
    assert!(
        hatch_peak.y >= 4.15 && (hatch_peak - Vec3::new(10.5, 4.25, -13.5)).length() < 2.2,
        "expected Pilot reeled onto FrameHatchDeck (~10.5, 4.25, -13.5), got {hatch_peak:?}"
    );
}
