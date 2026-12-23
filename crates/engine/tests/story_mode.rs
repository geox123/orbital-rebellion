use std::path::PathBuf;

use glam::Vec3;
use orbital_rebellion_engine::{
    ArmSide, ChassisPowerState, FIXED_DT, FrameEvent, FrameModelKind, FrameTuning,
    FrameVariantCatalog, HeadlessSimulation, KnoxEvent, LanternCoreId, LimbSocket, PilotInput,
    PilotTuning, ReactorOverdriveState, SectorScene, StoryCampaignState, StoryEvent,
    StoryMissionStatus, StoryStage, WeaponCatalog,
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
fn prototype_frame_is_story_exclusive_superior_accepts_crown_grafts_and_overdrives() {
    assert!(
        !FrameModelKind::ROSTER_ALL.contains(&FrameModelKind::Prototype),
        "Story Prototype must stay excluded from standard Multiplayer Skirmish roster"
    );
    let (mut sim, variants) = build_sim();
    let proto_spec = variants.spec(FrameModelKind::Prototype);
    let minute_spec = variants.spec(FrameModelKind::Minuteman);
    let vanguard_spec = variants.spec(FrameModelKind::Vanguard);

    assert!(proto_spec.max_core_armor > minute_spec.max_core_armor);
    assert!(proto_spec.max_core_armor > vanguard_spec.max_core_armor);
    assert!(proto_spec.dash_speed > minute_spec.dash_speed);
    assert!(proto_spec.dash_cooldown < minute_spec.dash_cooldown);

    // Spawn Prototype + Crown donor arm and verify universal Field Grafting on damaged shoulder.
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

    // Reactor Overdrive: burst activates, ramps heat, then cools down.
    sim.step(
        PilotInput {
            activate_overdrive: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let events = sim.drain_frame_events();
    assert!(events.contains(&FrameEvent::OverdriveActivated { frame_id: proto_id }));
    for _ in 0..10 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let active_od = sim
        .frames()
        .into_iter()
        .find(|f| f.id == proto_id)
        .unwrap()
        .overdrive;
    assert!(active_od.is_active());
    assert!(active_od.heat > 0.0);

    let total_ticks =
        ((ReactorOverdriveState::DURATION_SEC + ReactorOverdriveState::COOLDOWN_SEC + 0.5)
            / FIXED_DT) as usize;
    let mut cooled = false;
    for _ in 0..total_ticks {
        sim.step(PilotInput::default(), FIXED_DT);
        if sim
            .drain_frame_events()
            .contains(&FrameEvent::OverdriveCooled { frame_id: proto_id })
        {
            cooled = true;
            break;
        }
    }
    assert!(cooled, "Overdrive must complete venting cooldown");
    let _ = ArmSide::Right;
}

#[test]
fn story_campaign_carries_knox_bond_and_equipment_across_missions_and_persists_ron() {
    let (_, variants) = build_sim();
    let mut campaign = StoryCampaignState::new(&variants);
    assert_eq!(campaign.stage, StoryStage::Mission1FoundryAwakening);
    assert_eq!(campaign.hangar_profile.active_loadout.base_kind, FrameModelKind::Prototype);
    assert_eq!(campaign.knox_bond_level, 1);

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

    let ev2 = campaign.advance_stage();
    assert_eq!(campaign.stage, StoryStage::Mission2ConcordDefense);
    assert!(!ev2.is_empty());

    let tmp = std::env::temp_dir().join("orbital_rebellion_test_story_campaign.ron");
    campaign.save_ron(&tmp).expect("save story campaign");
    let loaded = StoryCampaignState::load_ron(&tmp).expect("load story campaign");
    let _ = std::fs::remove_file(&tmp);
    assert_eq!(loaded.knox_bond_level, 2);
    assert_eq!(loaded.unlocked_bond_lines.len(), campaign.unlocked_bond_lines.len());
    assert_eq!(
        loaded.hangar_profile.active_loadout.socket(LimbSocket::RightArm).origin_kind,
        FrameModelKind::Arbalest
    );
}

#[test]
fn destroying_irreplaceable_prototype_blocks_auto_recall_and_emits_mission_failed() {
    let (mut sim, variants) = build_sim();
    let mut campaign = StoryCampaignState::new(&variants);
    let proto_id = sim.spawn_frame(FrameModelKind::Prototype, Vec3::new(0.0, 0.2, 0.0), 0.0);
    sim.set_frame_power(proto_id, ChassisPowerState::Powered { core: LanternCoreId(1) });
    sim.set_story_irreplaceable_frame(Some(proto_id));

    // Destroy unmanned Prototype Frame -> MUST emit MissionFailed and MUST NOT auto-recall Knox!
    sim.damage_frame_limb(proto_id, LimbSocket::Core, 9999.0);
    let story_events = sim.drain_story_events();
    let knox_events = sim.drain_knox_events();
    assert!(story_events.iter().any(|e| matches!(
        e,
        StoryEvent::MissionFailed { frame_id, .. } if *frame_id == proto_id
    )));
    assert!(
        !knox_events
            .iter()
            .any(|e| matches!(e, KnoxEvent::CoreAutoRecalled { .. })),
        "irreplaceable Prototype destruction must NOT auto-recall Knox into a new body"
    );

    if let Some(StoryEvent::MissionFailed { reason, .. }) = story_events.first() {
        campaign.mark_mission_failed(reason.clone());
    }
    assert!(matches!(campaign.status, StoryMissionStatus::MissionFailed { .. }));

    campaign.hangar_profile.salvage_scrap = 50;
    campaign.retry_from_checkpoint();
    assert_eq!(campaign.status, StoryMissionStatus::Active);
}
