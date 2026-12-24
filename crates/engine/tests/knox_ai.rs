use std::path::PathBuf;

use glam::Vec3;
use orbital_rebellion_engine::{
    BakedNavMap, ChassisPowerState, DualScaleNavMaps, FIXED_DT, FrameModelKind, FrameTuning,
    HeadlessSimulation, KnoxBarkCatalog, KnoxBarkTrigger, KnoxCoreState, KnoxEvent, KnoxPosture,
    LimbSocket, NavActorScale, PilotInput, PilotTuning, SectorScene,
};

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(rel)
}

#[test]
fn bakes_and_loads_distinct_1_8m_and_7_0m_binary_navmaps_without_merging_clearances() {
    let pilot_path = repo_path("assets/nav/colonial_courtyard_pilot.nav");
    let frame_path = repo_path("assets/nav/colonial_courtyard_frame.nav");

    let maps = DualScaleNavMaps::load_files(&pilot_path, &frame_path)
        .expect("both baked .nav files must load cleanly");
    assert_eq!(maps.pilot.scale(), NavActorScale::Pilot);
    assert_eq!(maps.frame.scale(), NavActorScale::Frame);
    assert!(maps.pilot.polygon_count() > maps.frame.polygon_count());

    // Header magic check and swapped-file rejection.
    assert!(std::fs::read(&pilot_path).unwrap().starts_with(b"ORNAV001"));
    assert!(std::fs::read(&frame_path).unwrap().starts_with(b"ORNAV001"));
    assert!(
        DualScaleNavMaps::load_files(&frame_path, &pilot_path).is_err(),
        "swapped Pilot/Frame .nav files must be rejected"
    );
    assert!(BakedNavMap::from_bytes(b"BAD").is_err());
    let mut trailing = std::fs::read(&pilot_path).unwrap();
    trailing.push(0xAA);
    assert!(
        BakedNavMap::from_bytes(&trailing).is_err(),
        ".nav files with trailing unread bytes must be rejected"
    );
    let mut bad_header = std::fs::read(&pilot_path).unwrap();
    bad_header[9..13].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(
        BakedNavMap::from_bytes(&bad_header).is_err(),
        ".nav files with non-finite header floats must be rejected"
    );

    // 1.8m Pilot reaches OakBalconyDeck (y=3.5), while 7.0m Frame MUST NOT route onto it.
    let courtyard_south = Vec3::new(0.0, 0.05, 10.0);
    let balcony_deck = Vec3::new(16.0, 3.55, -7.0);
    assert!(maps.pilot.is_reachable(courtyard_south, balcony_deck));
    assert!(!maps.frame.is_reachable(courtyard_south, balcony_deck));
    let pilot_balcony_path = maps
        .pilot
        .find_path(courtyard_south, balcony_deck)
        .expect("1.8m Pilot navmap must reach OakBalconyDeck");
    assert!(
        pilot_balcony_path.last().is_some_and(|p| p.y > 3.0),
        "expected Pilot path to end on OakBalconyDeck (y>3.0), got {:?}",
        pilot_balcony_path.last()
    );
    assert!(
        maps.frame.find_path(courtyard_south, balcony_deck).is_none(),
        "7.0m Frame navmap must reject 1.8m-only OakBalconyDeck without merging clearances"
    );

    // 7.0m Frame routes smoothly around the central stone well across the courtyard floor.
    let frame_path_pts = maps
        .frame
        .find_path(Vec3::new(-6.0, 0.05, 10.0), Vec3::new(6.0, 0.05, -10.0))
        .expect("7.0m Frame navmap must route across the courtyard floor");
    assert!(!frame_path_pts.is_empty());
    assert!(
        frame_path_pts.iter().all(|p| p.y < 1.2),
        "expected Frame courtyard path to remain on ground level, got {frame_path_pts:?}"
    );
}

fn load_knox_sim() -> HeadlessSimulation {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    let pilot_tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let frame_tuning = FrameTuning::load_ron(repo_path("assets/tuning/frame.ron")).unwrap();
    let nav = DualScaleNavMaps::load_files(
        repo_path("assets/nav/colonial_courtyard_pilot.nav"),
        repo_path("assets/nav/colonial_courtyard_frame.nav"),
    )
    .unwrap();
    HeadlessSimulation::with_frame_tuning(&scene, pilot_tuning, frame_tuning).with_nav_maps(nav)
}

fn settle(sim: &mut HeadlessSimulation, ticks: u32) {
    for _ in 0..ticks {
        sim.step(PilotInput::default(), FIXED_DT);
    }
}

#[test]
fn autonomous_knox_routes_on_7m_navmap_without_balcony_wedging_and_executes_all_five_postures() {
    let mut sim = load_knox_sim();
    let frame_id = sim
        .frames()
        .into_iter()
        .find(|f| f.kind == FrameModelKind::Minuteman)
        .unwrap()
        .id;

    // Boot, embark, then eject so Knox runs autonomously inside Minuteman.
    sim.set_frame_pose(frame_id, Vec3::new(-6.0, 0.05, 8.0), 0.0);
    sim.set_pilot_pose(Vec3::new(-6.0, 0.05, 10.2), 0.0, 0.0);
    settle(&mut sim, 3);
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(matches!(
        sim.knox_snapshot().state,
        KnoxCoreState::PilotedByPlayer { frame_id: id, .. } if id == frame_id
    ));
    sim.step(
        PilotInput {
            eject: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(matches!(
        sim.knox_snapshot().state,
        KnoxCoreState::AutonomousFrame { frame_id: id, posture: KnoxPosture::Follow, .. } if id == frame_id
    ));

    // 1. Follow: Pilot flanks onto OakBalconyDeck (y=3.55); Knox closes ground distance without climbing onto balcony.
    let start_pos = sim.frames().into_iter().find(|f| f.id == frame_id).unwrap().position;
    sim.set_pilot_pose(Vec3::new(16.0, 3.55, -7.0), 0.0, 0.0);
    settle(&mut sim, 180);
    let followed_pos = sim.frames().into_iter().find(|f| f.id == frame_id).unwrap().position;
    assert!(
        followed_pos.y < 1.5,
        "autonomous 7m Frame must never wedge onto 1.8m-only balcony, got y={}",
        followed_pos.y
    );
    assert!(
        followed_pos.x > start_pos.x + 2.5,
        "expected Knox Follow to advance toward Pilot's balcony side: start={start_pos}, now={followed_pos}"
    );

    // 2. Guard: anchor stays near current spot even when Pilot moves far away.
    sim.step(
        PilotInput {
            knox_posture: Some(KnoxPosture::Guard),
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let guard_anchor = sim.knox_snapshot().guard_anchor.expect("Guard must record anchor");
    sim.set_pilot_pose(Vec3::new(-10.0, 0.05, 12.0), 0.0, 0.0);
    settle(&mut sim, 60);
    let guarded_pos = sim.frames().into_iter().find(|f| f.id == frame_id).unwrap().position;
    assert!(
        Vec3::new(guarded_pos.x - guard_anchor.x, 0.0, guarded_pos.z - guard_anchor.z).length() <= 4.5,
        "expected Guard posture to stay near anchor {guard_anchor}, got {guarded_pos}"
    );

    // 3. Suppress: engages visible living target dummy and deals real damage.
    let north_dummy_id = sim
        .dummies()
        .into_iter()
        .find(|d| d.name == "TargetDummy_WellNorth")
        .unwrap()
        .id;
    sim.set_frame_pose(frame_id, Vec3::new(0.0, 0.05, 4.0), 0.0);
    sim.step(
        PilotInput {
            knox_posture: Some(KnoxPosture::Suppress),
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    settle(&mut sim, 90);
    let dummy_hp = sim
        .dummies()
        .into_iter()
        .find(|d| d.id == north_dummy_id)
        .unwrap()
        .health;
    assert!(
        dummy_hp < 100.0,
        "expected Knox Suppress posture to fire at TargetDummy_WellNorth, hp still {dummy_hp}"
    );

    // 4. Hold: stops horizontal movement cleanly.
    sim.step(
        PilotInput {
            knox_posture: Some(KnoxPosture::Hold),
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    settle(&mut sim, 20);
    let held_frame = sim.frames().into_iter().find(|f| f.id == frame_id).unwrap();
    assert!(
        Vec3::new(held_frame.velocity.x, 0.0, held_frame.velocity.z).length() < 0.05,
        "expected Hold posture to stop horizontal velocity, got {:?}",
        held_frame.velocity
    );

    // 5. Embark: routes back to Pilot on open courtyard ground and flags embark_ready.
    sim.set_pilot_pose(Vec3::new(4.0, 0.05, 8.0), 0.0, 0.0);
    sim.step(
        PilotInput {
            knox_posture: Some(KnoxPosture::Embark),
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    settle(&mut sim, 180);
    assert!(
        sim.knox_snapshot().embark_ready,
        "expected Knox Embark posture to reach Pilot standoff and set embark_ready"
    );

    // Posture cycle advances cleanly through all 5 orders.
    sim.step(
        PilotInput {
            cycle_knox_posture: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.knox_snapshot().posture, KnoxPosture::Follow);
}

#[test]
fn contextual_knox_barks_trigger_on_flanks_heavy_damage_weapon_swaps_and_chassis_transfers() {
    let mut sim = load_knox_sim();
    let minuteman_id = sim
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

    // Posture orders while Core is carried by Pilot must not emit active-order events/barks.
    let _ = sim.drain_knox_events();
    let _ = sim.drain_knox_barks();
    sim.step(
        PilotInput {
            knox_posture: Some(KnoxPosture::Guard),
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(sim.drain_knox_events().is_empty());
    assert!(sim.drain_knox_barks().is_empty());

    // Invalid RON bark tuning with NaN pitch is rejected at parse time.
    let bad_ron = r#"(callsign: "KNOX", entries: [(trigger: Follow, lines: ["ok"], pitch_hz: NaN, duration_sec: 1.0, cooldown_sec: 1.0)])"#;
    assert!(KnoxBarkCatalog::from_ron_str(bad_ron).is_err());

    // 1. ChassisTransfer(Minuteman) on first Core slot.
    sim.set_frame_pose(minuteman_id, Vec3::new(-6.0, 0.05, 8.0), 0.0);
    sim.set_pilot_pose(Vec3::new(-6.0, 0.05, 10.2), 0.0, 0.0);
    settle(&mut sim, 3);
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let barks = sim.drain_knox_barks();
    let min_bark = barks
        .iter()
        .find(|b| b.trigger == KnoxBarkTrigger::ChassisTransfer(FrameModelKind::Minuteman))
        .expect("expected ChassisTransfer(Minuteman) bark");

    // 2. PostureOrder(Guard) bark on posture change.
    sim.step(
        PilotInput {
            eject: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let _ = sim.drain_knox_barks();
    sim.step(
        PilotInput {
            knox_posture: Some(KnoxPosture::Guard),
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(sim.drain_knox_barks().iter().any(|b| {
        b.trigger == KnoxBarkTrigger::PostureOrder(KnoxPosture::Guard)
    }));

    // 3. PilotFlank bark triggers when Pilot flanks from OakBalconyDeck (y >= 2.8m) and respects cooldown.
    sim.set_pilot_pose(Vec3::new(16.0, 3.55, -7.0), 0.0, 0.0);
    settle(&mut sim, 5);
    let flank_barks: Vec<_> = sim
        .drain_knox_barks()
        .into_iter()
        .filter(|b| b.trigger == KnoxBarkTrigger::PilotFlank)
        .collect();
    assert_eq!(flank_barks.len(), 1, "expected exactly 1 PilotFlank bark within cooldown");

    // 4. HeavyDamage bark triggers on heavy Core drop or limb severance.
    sim.damage_frame_limb(minuteman_id, LimbSocket::Core, 220.0);
    settle(&mut sim, 1);
    assert!(
        sim.drain_knox_barks()
            .iter()
            .any(|b| b.trigger == KnoxBarkTrigger::HeavyDamage),
        "expected HeavyDamage bark when Knox Frame drops <= 50% Core"
    );

    // 5. WeaponSwap bark triggers on Pilot dropped-weapon swap.
    let pickup = sim.dropped_weapons()[0].clone();
    sim.set_pilot_pose(Vec3::new(pickup.position.x, 0.05, pickup.position.z + 0.4), 0.0, 0.0);
    settle(&mut sim, 3);
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(
        sim.drain_knox_barks()
            .iter()
            .any(|b| b.trigger == KnoxBarkTrigger::WeaponSwap),
        "expected WeaponSwap bark on Pilot weapon pickup"
    );

    // 6. Transferring Core into RoyalDragoon fires a distinct ChassisTransfer(RoyalDragoon) bark.
    let min_pos = sim.frames().into_iter().find(|f| f.id == minuteman_id).unwrap().position;
    sim.set_pilot_pose(min_pos + Vec3::new(0.0, 0.05, 2.2), 0.0, 0.0);
    settle(&mut sim, 2);
    sim.step(
        PilotInput {
            extract_core: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let dragoon_pos = sim.frames().into_iter().find(|f| f.id == dragoon_id).unwrap().position;
    sim.set_pilot_pose(dragoon_pos + Vec3::new(0.0, 0.05, 2.2), 0.0, 0.0);
    settle(&mut sim, 2);
    let _ = sim.drain_knox_barks();
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let drg_bark = sim
        .drain_knox_barks()
        .into_iter()
        .find(|b| b.trigger == KnoxBarkTrigger::ChassisTransfer(FrameModelKind::RoyalDragoon))
        .expect("expected ChassisTransfer(RoyalDragoon) bark");
    assert_ne!(drg_bark.subtitle, min_bark.subtitle);
}

#[test]
fn destroying_a_different_powered_chassis_cannot_recall_its_core_to_the_pilot() {
    let mut sim = load_knox_sim();
    let pad = Vec3::new(-6., 0.05, 8.);
    let id = sim.spawn_frame(FrameModelKind::IronwallSapper, pad, 0.);
    sim.set_pilot_pose(pad + 1.5 * Vec3::Z, 0., 0.);
    sim.step(
        PilotInput {
            interact: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    let before = sim.knox_snapshot().state;
    assert!(matches!(before, KnoxCoreState::PilotedByPlayer { frame_id, .. } if frame_id == id));
    let hostile = sim.spawn_frame(FrameModelKind::Arbalest, Vec3::new(8., 0.1, 2.), 0.);
    sim.set_frame_power(
        hostile,
        ChassisPowerState::Powered {
            core: orbital_rebellion_engine::LanternCoreId(100 + hostile),
        },
    );
    sim.damage_frame(hostile, 5000.);
    assert!(sim.frame_combat_snapshot(hostile).unwrap().downed);
    assert_eq!(sim.knox_snapshot().state, before);
    assert!(!sim.snapshot().has_lantern_core);
    assert!(
        !sim.drain_knox_events()
            .iter()
            .any(|event| matches!(event, KnoxEvent::CoreAutoRecalled { .. }))
    );
    assert!(
        !sim.drain_knox_barks()
            .iter()
            .any(|b| b.trigger == KnoxBarkTrigger::ChassisDestroyedRecall)
    );
}

#[test]
fn destroying_unmanned_chassis_auto_recalls_lantern_core_intact_to_pilot_to_boot_another_chassis() {
    let mut sim = load_knox_sim();
    let minuteman_id = sim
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

    // Boot Minuteman, then eject so Knox operates autonomously while Pilot is on foot.
    sim.set_frame_pose(minuteman_id, Vec3::new(-6.0, 0.05, 8.0), 0.0);
    sim.set_pilot_pose(Vec3::new(-6.0, 0.05, 10.2), 0.0, 0.0);
    settle(&mut sim, 3);
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let core = match sim.active_frame().unwrap().power {
        ChassisPowerState::Powered { core } => core,
        ChassisPowerState::Inert => panic!("Minuteman should be powered"),
    };
    sim.step(
        PilotInput {
            eject: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(!sim.snapshot().has_lantern_core);

    // Destroy the unmanned Minuteman Chassis while Pilot is on foot.
    let _ = sim.drain_knox_events();
    let _ = sim.drain_knox_barks();
    sim.damage_frame_limb(minuteman_id, LimbSocket::Core, 500.0);

    let destroyed_frame = sim.frames().into_iter().find(|f| f.id == minuteman_id).unwrap();
    assert_eq!(destroyed_frame.power, ChassisPowerState::Inert);
    assert!(sim.frame_combat_snapshot(minuteman_id).unwrap().downed);
    assert!(
        sim.snapshot().has_lantern_core,
        "Lantern Core must auto-recall intact to Pilot when unmanned Chassis explodes"
    );
    assert_eq!(
        sim.knox_snapshot().state,
        KnoxCoreState::CarriedByPilot { core }
    );
    assert!(sim.drain_knox_events().iter().any(|e| matches!(
        e,
        KnoxEvent::CoreAutoRecalled {
            core: c,
            destroyed_frame_id: id,
        } if *c == core && *id == minuteman_id
    )));
    assert!(sim.drain_knox_barks().iter().any(|b| {
        b.trigger == KnoxBarkTrigger::ChassisDestroyedRecall
    }));

    // Destroyed wreck must NOT hijack nearby_frame interaction prompts after auto-recall.
    let wreck_pos = destroyed_frame.position;
    sim.set_pilot_pose(wreck_pos + Vec3::new(0.0, 0.05, 2.0), 0.0, 0.0);
    settle(&mut sim, 2);
    assert!(
        sim.nearby_frame().is_none_or(|f| f.id != minuteman_id),
        "destroyed wreck must not be offered by nearby_frame()"
    );

    // Pilot walks to inert RoyalDragoon and boots it with the recalled Lantern Core.
    let dragoon_pos = sim.frames().into_iter().find(|f| f.id == dragoon_id).unwrap().position;
    sim.set_pilot_pose(dragoon_pos + Vec3::new(0.0, 0.05, 2.2), 0.0, 0.0);
    settle(&mut sim, 2);
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.snapshot().active_frame_id, Some(dragoon_id));
    assert_eq!(
        sim.active_frame().unwrap().power,
        ChassisPowerState::Powered { core }
    );
}
