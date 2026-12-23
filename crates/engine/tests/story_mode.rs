use std::path::PathBuf;

use glam::Vec3;
use orbital_rebellion_engine::{
    ArmSide, BarnHangarProfile, ChassisPowerState, DeploymentSector, FIXED_DT, FrameEvent,
    FrameModelKind, FrameTuning, FrameVariantCatalog, HeadlessSimulation, KnoxEvent,
    LanternCoreId, LimbSocket, PilotInput, PilotTuning, ReactorKind, ReactorOverdriveState,
    SectorScene, StoryCampaignState, StoryEvent, StoryMissionStatus, StoryStage, WeaponCatalog,
};

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(rel)
}

fn build_sim() -> (HeadlessSimulation, FrameVariantCatalog) {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    let pilot_tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let frame_tuning = FrameTuning::load_ron(repo_path("assets/tuning/frame.ron")).unwrap();
    let variants =
        FrameVariantCatalog::load_ron(repo_path("assets/tuning/frame_variants.ron")).unwrap();
    let sim = HeadlessSimulation::with_all_catalogs(
        &scene,
        pilot_tuning,
        WeaponCatalog::default(),
        frame_tuning,
        variants.clone(),
    );
    (sim, variants)
}

#[test]
fn prototype_is_story_exclusive_and_superior_to_standard_variants() {
    assert!(!FrameModelKind::ROSTER_ALL.contains(&FrameModelKind::Prototype));
    let (_, variants) = build_sim();
    let proto = variants.spec(FrameModelKind::Prototype);
    for std_kind in FrameModelKind::ROSTER_ALL {
        let s = variants.spec(std_kind);
        assert!(proto.max_core_armor > s.max_core_armor);
    }
    let min_spec = variants.spec(FrameModelKind::Minuteman);
    assert!(proto.dash_speed > min_spec.dash_speed);
    assert!(proto.dash_cooldown < min_spec.dash_cooldown);
}

#[test]
fn prototype_accepts_crown_graft_and_executes_overdrive_burst_heat_and_cooldown() {
    let (mut sim, _) = build_sim();
    let proto_id = sim.spawn_frame(FrameModelKind::Prototype, Vec3::new(0.0, 0.2, 0.0), 0.0);
    let donor_id = sim.spawn_frame(FrameModelKind::Arbalest, Vec3::new(10.0, 0.2, 0.0), 0.0);
    sim.set_frame_power(proto_id, ChassisPowerState::Powered { core: LanternCoreId(1) });
    sim.damage_frame_limb(proto_id, LimbSocket::RightArm, 300.0);
    sim.damage_frame_limb(donor_id, LimbSocket::Core, 9999.0);
    let arb_right = sim
        .severed_debris()
        .into_iter()
        .find(|d| d.origin_kind == FrameModelKind::Arbalest && d.salvageable_arm == Some(ArmSide::Right))
        .expect("severed Arbalest right arm debris");
    sim.set_frame_pose(proto_id, arb_right.position + Vec3::new(1.0, 0.0, 0.0), 0.0);
    sim.set_pilot_pose(arb_right.position + Vec3::new(1.0, 0.0, 1.5), 0.0, 0.0);
    sim.step(PilotInput { interact: true, ..PilotInput::default() }, FIXED_DT);
    assert_eq!(sim.snapshot().active_frame_id, Some(proto_id));
    for _ in 0..105 {
        sim.step(PilotInput { graft: true, ..PilotInput::default() }, FIXED_DT);
    }
    let combat = sim
        .frame_combat_snapshots()
        .into_iter()
        .find(|c| c.frame_id == proto_id)
        .unwrap();
    assert_eq!(combat.limb(LimbSocket::RightArm).origin_kind, FrameModelKind::Arbalest);

    sim.step(PilotInput { activate_overdrive: true, ..PilotInput::default() }, FIXED_DT);
    assert!(sim.drain_frame_events().contains(&FrameEvent::OverdriveActivated { frame_id: proto_id }));
    for _ in 0..10 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let od = sim.frames().into_iter().find(|f| f.id == proto_id).unwrap().overdrive;
    assert!(od.is_active());
    assert!(od.heat > 0.0);
    assert!((od.speed_mult() - ReactorOverdriveState::SPEED_MULT).abs() < 1e-4);
    assert!((od.dash_cooldown_mult() - ReactorOverdriveState::DASH_COOLDOWN_MULT).abs() < 1e-4);
    assert!((od.fire_rate_mult() - ReactorOverdriveState::FIRE_RATE_MULT).abs() < 1e-4);
    assert!(!od.can_activate());

    // Eject while Overdrive is active/venting and verify cooldown finishes even while unoccupied.
    sim.step(PilotInput { eject: true, ..PilotInput::default() }, FIXED_DT);
    assert!(sim.snapshot().active_frame_id.is_none());

    let max_ticks =
        ((ReactorOverdriveState::DURATION_SEC + ReactorOverdriveState::COOLDOWN_SEC + 0.5)
            / FIXED_DT) as usize;
    let mut cooled = false;
    for _ in 0..max_ticks {
        sim.step(PilotInput::default(), FIXED_DT);
        if sim.drain_frame_events().contains(&FrameEvent::OverdriveCooled { frame_id: proto_id }) {
            cooled = true;
            break;
        }
    }
    assert!(cooled);
}

#[test]
fn story_campaign_carries_knox_bond_and_equipment_across_missions_and_persists_ron() {
    let (mut sim_m1, variants) = build_sim();
    let mut campaign = StoryCampaignState::new(&variants);
    assert_eq!(campaign.stage, StoryStage::Mission1FoundryAwakening);
    assert_eq!(campaign.hangar_profile.active_loadout.base_kind, FrameModelKind::Prototype);

    let ev1 = campaign.advance_stage();
    assert_eq!(campaign.stage, StoryStage::InterludeHangar1);
    assert_eq!(campaign.knox_bond_level, 2);
    assert!(ev1.iter().any(|e| matches!(e, StoryEvent::BondDialogueUnlocked { .. })));

    let arbalest_right = campaign
        .hangar_profile
        .salvage_inventory
        .iter()
        .find(|p| p.part.socket == LimbSocket::RightArm && p.part.origin_kind == FrameModelKind::Arbalest)
        .unwrap()
        .id;
    campaign.hangar_profile.swap_socket_from_salvage(arbalest_right).unwrap();
    let crown_donor = sim_m1.spawn_frame(FrameModelKind::Aegis, Vec3::new(3.0, 0.2, 0.0), 0.0);
    sim_m1.damage_frame_limb(crown_donor, LimbSocket::Core, 9999.0);
    assert!(campaign.hangar_profile.harvest_combat_salvage(&sim_m1) >= 1);

    let _ = campaign.advance_stage();
    assert_eq!(campaign.stage, StoryStage::Mission2ConcordDefense);

    let tmp = std::env::temp_dir().join("orbital_rebellion_test_story_campaign.ron");
    campaign.save_ron(&tmp).unwrap();
    let loaded = StoryCampaignState::load_ron(&tmp).unwrap();
    let _ = std::fs::remove_file(&tmp);

    let (mut sim_m2, _) = build_sim();
    let m2_id = sim_m2.frames()[0].id;
    sim_m2.apply_chassis_loadout(m2_id, &loaded.hangar_profile.active_loadout).unwrap();
    let combat = sim_m2.frame_combat_snapshots().into_iter().find(|c| c.frame_id == m2_id).unwrap();
    assert_eq!(combat.kind, FrameModelKind::Prototype);
    assert_eq!(combat.limb(LimbSocket::RightArm).origin_kind, FrameModelKind::Arbalest);
    assert_eq!(loaded.knox_bond_level, 2);
}

#[test]
fn destroying_irreplaceable_prototype_blocks_auto_recall_and_emits_mission_failed() {
    let (mut sim, variants) = build_sim();
    let mut campaign = StoryCampaignState::new(&variants);
    let proto_id = sim.spawn_frame(FrameModelKind::Prototype, Vec3::new(0.0, 0.2, 0.0), 0.0);
    sim.set_frame_power(proto_id, ChassisPowerState::Powered { core: LanternCoreId(1) });
    sim.set_story_irreplaceable_frame(Some(proto_id));

    sim.damage_frame_limb(proto_id, LimbSocket::Core, 9999.0);
    let story_events = sim.drain_story_events();
    let knox_events = sim.drain_knox_events();
    assert!(story_events.iter().any(|e| matches!(
        e,
        StoryEvent::MissionFailed { frame_id, .. } if *frame_id == proto_id
    )));
    assert!(!knox_events.iter().any(|e| matches!(e, KnoxEvent::CoreAutoRecalled { .. })));

    if let Some(StoryEvent::MissionFailed { reason, .. }) = story_events.first() {
        campaign.mark_mission_failed(reason.clone());
    }
    assert!(matches!(campaign.status, StoryMissionStatus::MissionFailed { .. }));

    // Checkpoint retry must restore full Prototype socket durability even at 0 scrap.
    campaign.hangar_profile.salvage_scrap = 0;
    campaign.hangar_profile.active_loadout.socket_mut(LimbSocket::Core).durability = 10.0;
    campaign.retry_from_checkpoint();
    assert_eq!(campaign.status, StoryMissionStatus::Active);
    let core = campaign.hangar_profile.active_loadout.socket(LimbSocket::Core);
    assert_eq!(core.durability, core.max_durability);

    // Piloted Prototype destruction also emits MissionFailed.
    let (mut sim2, _) = build_sim();
    let p_id = sim2.spawn_frame(FrameModelKind::Prototype, Vec3::new(0.0, 0.2, 0.0), 0.0);
    sim2.set_frame_power(p_id, ChassisPowerState::Powered { core: LanternCoreId(1) });
    sim2.set_story_irreplaceable_frame(Some(p_id));
    sim2.set_pilot_pose(Vec3::new(0.0, 0.2, 1.5), 0.0, 0.0);
    sim2.step(PilotInput { interact: true, ..PilotInput::default() }, FIXED_DT);
    assert_eq!(sim2.snapshot().active_frame_id, Some(p_id));
    sim2.damage_frame_limb(p_id, LimbSocket::Core, 9999.0);
    assert!(sim2.drain_story_events().iter().any(|e| matches!(
        e,
        StoryEvent::MissionFailed { frame_id, .. } if *frame_id == p_id
    )));
}

#[test]
fn story_campaign_resumes_at_saved_sector_and_isolates_prototype_from_multiplayer_profile() {
    let (_, variants) = build_sim();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("orbital_rebellion_story_isolation_{nanos}"));
    let saves = root.join("saves");
    let story_path = saves.join("story_campaign.ron");
    let mp_path = saves.join("barn_hangar_profile.ron");

    let mut mp_profile = BarnHangarProfile::starter(FrameModelKind::Minuteman, &variants);
    mp_profile.salvage_scrap = 75;
    mp_profile.selected_sector = DeploymentSector::Courtyard;
    mp_profile.save_ron(&mp_path).unwrap();

    let mut story = StoryCampaignState::new(&variants);
    story.hangar_profile.salvage_scrap = 310;
    story
        .hangar_profile
        .set_reactor(ReactorKind::OverclockedFoundryCore);
    // Advance to InterludeHangar1 -> Mission2ConcordDefense -> InterludeHangar2 -> Mission3CoastalStarFort.
    story.advance_stage();
    assert!(story.stage.is_hangar_interlude());
    assert_eq!(story.stage.sector(), None);

    story.advance_stage();
    assert_eq!(story.stage, StoryStage::Mission2ConcordDefense);
    story.hangar_profile.selected_sector = DeploymentSector::ConcordValley;
    story.save_ron(&story_path).unwrap();

    let loaded_m2 = StoryCampaignState::load_ron(&story_path).unwrap();
    assert_eq!(loaded_m2.stage.sector(), Some(DeploymentSector::ConcordValley));
    assert_eq!(
        loaded_m2.hangar_profile.active_loadout.base_kind,
        FrameModelKind::Prototype
    );
    assert_eq!(
        loaded_m2.hangar_profile.active_loadout.reactor,
        ReactorKind::OverclockedFoundryCore
    );
    assert_eq!(loaded_m2.hangar_profile.salvage_scrap, 310);

    story.advance_stage();
    story.advance_stage();
    assert_eq!(story.stage, StoryStage::Mission3CoastalStarFort);
    story.hangar_profile.selected_sector = DeploymentSector::CoastalStarFort;
    story.save_ron(&story_path).unwrap();

    let loaded_m3 = StoryCampaignState::load_ron(&story_path).unwrap();
    assert_eq!(
        loaded_m3.stage.sector(),
        Some(DeploymentSector::CoastalStarFort)
    );
    assert_eq!(
        loaded_m3.hangar_profile.active_loadout.base_kind,
        FrameModelKind::Prototype
    );

    // Multiplayer profile must remain completely untouched and free of Prototype.
    let loaded_mp = BarnHangarProfile::load_ron(&mp_path).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(loaded_mp.active_loadout.base_kind, FrameModelKind::Minuteman);
    assert_ne!(loaded_mp.active_loadout.base_kind, FrameModelKind::Prototype);
    assert_eq!(loaded_mp.salvage_scrap, 75);
    assert_eq!(loaded_mp.selected_sector, DeploymentSector::Courtyard);
    assert_eq!(
        loaded_mp.active_loadout.reactor,
        ReactorKind::MilitiaFoundryDynamo
    );
}
