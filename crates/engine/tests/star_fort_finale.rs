use std::path::PathBuf;

use glam::Vec3;
use orbital_rebellion_engine::{
    BASTION_PEDESTAL_POS, ChassisPowerState, DualScaleNavMaps, FIXED_DT, FinaleConfig,
    FinaleEvent, FinalePhase, FrameModelKind, FrameTuning, FrameVariantCatalog,
    HeadlessSimulation, KNOX_LAST_SHOOTING_BARK, KnoxEvent, LanternCoreId, LimbSocket, PilotInput,
    PilotTuning, SectorScene, StoryEvent, WeaponCatalog,
};

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(rel)
}

#[test]
fn coastal_star_fort_loads_scene_and_dual_scale_navmaps() {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/coastal_star_fort.glb"))
        .expect("coastal_star_fort.glb loads");
    assert!(!scene.frame_spawns.is_empty());
    assert!(!scene.unit_spawners.is_empty());
    let nav = DualScaleNavMaps::load_files(
        repo_path("assets/nav/coastal_star_fort_pilot.nav"),
        repo_path("assets/nav/coastal_star_fort_frame.nav"),
    )
    .expect("star fort dual-scale navmaps load");
    assert!(nav.pilot.polygon_count() > 0);
    assert!(nav.frame.polygon_count() > 0);
}

#[test]
fn last_shooting_sacrifice_runs_end_to_end_without_premature_game_over() {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/coastal_star_fort.glb")).unwrap();
    let pilot_tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let frame_tuning = FrameTuning::load_ron(repo_path("assets/tuning/frame.ron")).unwrap();
    let variants =
        FrameVariantCatalog::load_ron(repo_path("assets/tuning/frame_variants.ron")).unwrap();

    let mut sim = HeadlessSimulation::with_all_catalogs(
        &scene,
        pilot_tuning,
        WeaponCatalog::default(),
        frame_tuning,
        variants,
    );
    let proto_id = sim
        .frames()
        .into_iter()
        .find(|f| f.kind == FrameModelKind::Prototype)
        .expect("Star-Fort spawns Prototype Frame")
        .id;
    sim.set_frame_power(proto_id, ChassisPowerState::Powered { core: LanternCoreId(1) });
    // Start Prototype away from the pedestal to verify pedestal sync on sacrifice transition.
    sim.set_frame_pose(proto_id, Vec3::new(9.0, 0.2, 6.0), 1.1);
    sim.set_pilot_pose(Vec3::new(9.0, 0.2, 7.5), 0.0, 0.0);
    sim.step(PilotInput { interact: true, ..PilotInput::default() }, FIXED_DT);
    assert_eq!(sim.snapshot().active_frame_id, Some(proto_id));

    sim.enable_star_fort_finale(
        proto_id,
        FinaleConfig {
            holdout_duration_sec: 0.6,
            ..FinaleConfig::default()
        },
    );
    // Attempt lethal RightArm damage during holdout; RightArm must stay intact for Last Shooting.
    sim.damage_frame_limb(proto_id, LimbSocket::RightArm, 9999.0);
    assert!(!sim.frame_combat_snapshot(proto_id).unwrap().limb(LimbSocket::RightArm).severed);

    let mut saw_thrown = false;
    let mut saw_detached = false;
    let mut saw_overloaded = false;
    let mut saw_vertical_lock = false;
    let mut saw_beam = false;
    let mut saw_final_bark = false;
    let mut saw_completed = false;
    let mut max_aim_y = 0.0_f32;

    for _ in 0..700 {
        sim.step(PilotInput::default(), FIXED_DT);
        assert!(
            sim.drain_story_events()
                .iter()
                .all(|e| !matches!(e, StoryEvent::MissionFailed { .. })),
            "finale sacrifice must never trigger premature MissionFailed"
        );
        assert!(
            sim.drain_knox_events()
                .iter()
                .all(|e| !matches!(e, KnoxEvent::CoreAutoRecalled { .. })),
            "Knox must remain inside the Prototype Frame during the sacrifice"
        );
        for ev in sim.drain_finale_events() {
            match ev {
                FinaleEvent::PilotLaunchedToSafety { .. } => {
                    saw_thrown = true;
                    assert!(sim.snapshot().active_frame_id.is_none());
                    let combat = sim.frame_combat_snapshot(proto_id).unwrap();
                    assert!((combat.position - BASTION_PEDESTAL_POS).length() < 0.1);
                    // Re-boarding must be locked once Knox seals the hatch.
                    sim.set_pilot_pose(BASTION_PEDESTAL_POS + Vec3::new(0.0, 0.2, 1.5), 0.0, 0.0);
                    sim.step(PilotInput { interact: true, ..PilotInput::default() }, FIXED_DT);
                    assert!(sim.snapshot().active_frame_id.is_none());
                }
                FinaleEvent::SacrificeSocketsDetached { frame_id } if frame_id == proto_id => {
                    saw_detached = true;
                    // Lethal Core damage during sacrifice must NOT emit MissionFailed.
                    sim.damage_frame_limb(proto_id, LimbSocket::Core, 9999.0);
                }
                FinaleEvent::CoreOverloaded { frame_id } if frame_id == proto_id => {
                    saw_overloaded = true;
                }
                FinaleEvent::VerticalAimLocked { frame_id } if frame_id == proto_id => {
                    saw_vertical_lock = true;
                }
                FinaleEvent::LastShootingFired { origin, apex, .. } => {
                    saw_beam = true;
                    assert!(apex.y - origin.y > 250.0);
                }
                FinaleEvent::KnoxSubtitle { text } if text == KNOX_LAST_SHOOTING_BARK => {
                    saw_final_bark = true;
                }
                FinaleEvent::FinaleCompleted => saw_completed = true,
                _ => {}
            }
        }
        if let Some(c) = sim.frame_combat_snapshot(proto_id)
            && saw_vertical_lock
        {
            max_aim_y = max_aim_y.max(c.right_arm_pose.aim_dir.y);
        }
        if saw_completed {
            break;
        }
    }

    assert!(saw_thrown && saw_detached && saw_overloaded && saw_vertical_lock && saw_beam && saw_final_bark && saw_completed);
    assert!(max_aim_y > 0.98, "surviving right arm must lock +90 deg vertically, got y={max_aim_y}");

    let combat = sim.frame_combat_snapshot(proto_id).unwrap();
    assert!(combat.limb(LimbSocket::Head).severed);
    assert!(combat.limb(LimbSocket::LeftArm).severed);
    assert!(!combat.limb(LimbSocket::RightArm).severed);
    assert!(sim.severed_debris().iter().any(|d| d.source_frame_id == proto_id && d.socket == LimbSocket::Head));
    assert!(sim.severed_debris().iter().any(|d| d.source_frame_id == proto_id && d.socket == LimbSocket::LeftArm));
    assert!(sim.socket_hazards().iter().any(|h| h.frame_id == proto_id && h.socket == LimbSocket::Head));
    assert!(sim.socket_hazards().iter().any(|h| h.frame_id == proto_id && h.socket == LimbSocket::LeftArm));
    assert!(matches!(sim.finale_snapshot().unwrap().phase, FinalePhase::EndCredits { .. }));
}
