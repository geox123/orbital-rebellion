use std::path::PathBuf;

use glam::Vec3;
use orbital_rebellion_engine::{
    CapturePointId, DualScaleNavMaps, FIXED_DT, Faction, FrameTuning, FrameVariantCatalog,
    HeadlessSimulation, KnoxPosture, MatchOutcome, PilotInput, PilotTuning, RespawnSectorChoice,
    SectorScene, SkirmishConfig, SkirmishEvent, TacticalCommand,
};

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(rel)
}

fn load_concord_sim(config: SkirmishConfig) -> (HeadlessSimulation, SectorScene) {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/concord_valley.glb")).unwrap();
    let pilot_tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let frame_tuning = FrameTuning::load_ron(repo_path("assets/tuning/frame.ron")).unwrap();
    let variants =
        FrameVariantCatalog::load_ron(repo_path("assets/tuning/frame_variants.ron")).unwrap();
    let nav = DualScaleNavMaps::load_files(
        repo_path("assets/nav/concord_valley_pilot.nav"),
        repo_path("assets/nav/concord_valley_frame.nav"),
    )
    .unwrap();
    let mut sim = HeadlessSimulation::with_all_catalogs(
        &scene,
        pilot_tuning,
        orbital_rebellion_engine::WeaponCatalog::default(),
        frame_tuning,
        variants,
    )
    .with_nav_maps(nav);
    sim.enable_skirmish(&scene, config);
    (sim, scene)
}

#[test]
fn concord_valley_loads_dual_navmaps_objectives_and_tiered_24v24_roster() {
    let (mut sim, scene) = load_concord_sim(SkirmishConfig::default());
    assert_eq!(scene.capture_zones.len(), 3);
    assert!(scene.foliage_trees.len() >= 16);
    let snap = sim.skirmish_snapshot().expect("skirmish active");
    assert_eq!(snap.zones.len(), 3);
    assert!(
        (4..=8).contains(&snap.active_hero_frames),
        "expected 4-8 active hero Frames, got {}",
        snap.active_hero_frames
    );
    assert!(
        snap.infantry.len() >= 36,
        "expected ~40 lightweight Infantry bots, got {}",
        snap.infantry.len()
    );
    assert!(!snap.abandoned_chassis_ids.is_empty());

    // Step 120 ticks and verify Infantry advance toward objectives without panicking.
    let start_x = snap.infantry[0].position.x;
    for _ in 0..120 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let after = sim.skirmish_snapshot().unwrap();
    assert!((after.infantry[0].position.x - start_x).abs() > 1.0);
}

#[test]
fn capture_ownership_drives_ticket_bleed_and_match_win_and_loss_termination() {
    // 1. Militia Victory via Zone B capture + majority ticket bleed.
    let win_cfg = SkirmishConfig {
        starting_tickets: 10.0,
        ticket_bleed_per_sec: 10.0,
        capture_rate_per_sec: 4.0,
        respawn_delay_sec: 1.0,
        pilot_faction: Faction::ContinentalMilitia,
    };
    let (mut win_sim, _) = load_concord_sim(win_cfg);
    let zone_b = win_sim
        .skirmish_snapshot()
        .unwrap()
        .zones
        .into_iter()
        .find(|z| z.id == CapturePointId::B)
        .unwrap()
        .position;
    win_sim.set_pilot_pose(zone_b + Vec3::Y * 0.2, 0.0, 0.0);
    let mut captured_b = false;
    let mut won = false;
    for _ in 0..300 {
        win_sim.step(PilotInput::default(), FIXED_DT);
        for ev in win_sim.drain_skirmish_events() {
            match ev {
                SkirmishEvent::ZoneCaptured {
                    zone: CapturePointId::B,
                    owner: Some(Faction::ContinentalMilitia),
                } => captured_b = true,
                SkirmishEvent::MatchEnded {
                    winner: Faction::ContinentalMilitia,
                } => won = true,
                _ => {}
            }
        }
        if won {
            break;
        }
    }
    assert!(captured_b, "expected Militia Pilot to capture Zone B");
    assert!(won, "expected majority ticket bleed to terminate with Militia victory");
    assert_eq!(
        win_sim.skirmish_snapshot().unwrap().outcome,
        MatchOutcome::Victory {
            winner: Faction::ContinentalMilitia
        }
    );

    // 2. Crown Victory (Militia Defeat) when Orbital Crown holds majority zone.
    let lose_cfg = SkirmishConfig {
        starting_tickets: 8.0,
        ticket_bleed_per_sec: 10.0,
        capture_rate_per_sec: 4.0,
        respawn_delay_sec: 1.0,
        pilot_faction: Faction::OrbitalCrown,
    };
    let (mut lose_sim, _) = load_concord_sim(lose_cfg);
    lose_sim.set_pilot_pose(zone_b + Vec3::Y * 0.2, 0.0, 0.0);
    let mut crown_won = false;
    for _ in 0..300 {
        lose_sim.step(PilotInput::default(), FIXED_DT);
        if lose_sim.drain_skirmish_events().iter().any(|e| {
            matches!(
                e,
                SkirmishEvent::MatchEnded {
                    winner: Faction::OrbitalCrown
                }
            )
        }) {
            crown_won = true;
            break;
        }
    }
    assert!(crown_won, "expected Crown majority zone bleed to end in Crown victory");
}

#[test]
fn tactical_map_orders_respawn_sectors_and_refuses_infantry_mind_hopping() {
    let config = SkirmishConfig {
        starting_tickets: 300.0,
        ticket_bleed_per_sec: 2.0,
        capture_rate_per_sec: 4.0,
        respawn_delay_sec: 0.5,
        pilot_faction: Faction::ContinentalMilitia,
    };
    let (mut sim, _) = load_concord_sim(config);

    // Mind-hopping into an Infantry bot MUST be refused.
    let inf_id = sim.skirmish_snapshot().unwrap().infantry[0].id;
    sim.issue_tactical_command(TacticalCommand::AttemptMindHopInfantry { infantry_id: inf_id });
    assert!(sim.drain_skirmish_events().iter().any(|e| matches!(
        e,
        SkirmishEvent::MindHopRefusedEmbodiedPilot { infantry_id } if *infantry_id == inf_id
    )));

    // Squad objective order redirects allied Infantry.
    sim.issue_tactical_command(TacticalCommand::OrderSquadObjective(CapturePointId::C));
    assert!(sim.drain_skirmish_events().iter().any(|e| matches!(
        e,
        SkirmishEvent::SquadObjectiveOrdered { zone: CapturePointId::C }
    )));
    assert!(sim.skirmish_snapshot().unwrap().infantry.iter().filter(|i| i.faction == Faction::ContinentalMilitia).all(|i| i.objective == CapturePointId::C));

    // OrderPartnerPosture delegates cleanly (ignored while CarriedByPilot).
    sim.issue_tactical_command(TacticalCommand::OrderPartnerPosture(KnoxPosture::Guard));

    // Selecting an unowned zone (C) falls back safely to HomeBase on respawn.
    sim.issue_tactical_command(TacticalCommand::SelectRespawn(RespawnSectorChoice::Zone(
        CapturePointId::C,
    )));
    sim.damage_pilot(999.0);
    for _ in 0..45 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    assert!(sim.drain_skirmish_events().iter().any(|e| matches!(
        e,
        SkirmishEvent::PilotRespawned {
            choice: RespawnSectorChoice::HomeBase,
            ..
        }
    )));

    // Capture [A], select it as respawn, down Pilot, verify respawn lands at [A].
    let zone_a = sim
        .skirmish_snapshot()
        .unwrap()
        .zones
        .into_iter()
        .find(|z| z.id == CapturePointId::A)
        .unwrap()
        .position;
    sim.set_pilot_pose(zone_a + Vec3::Y * 0.2, 0.0, 0.0);
    for _ in 0..30 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    sim.issue_tactical_command(TacticalCommand::SelectRespawn(RespawnSectorChoice::Zone(
        CapturePointId::A,
    )));
    sim.damage_pilot(999.0);
    assert!(sim.skirmish_snapshot().unwrap().pilot_downed);
    for _ in 0..45 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let after = sim.skirmish_snapshot().unwrap();
    assert!(!after.pilot_downed);
    let p_pos = sim.snapshot().position;
    assert!(
        Vec3::new(p_pos.x - zone_a.x, 0.0, p_pos.z - zone_a.z).length() < 12.0,
        "expected respawn near captured Zone A ({zone_a}), got {p_pos}"
    );
}
