use std::path::PathBuf;

use glam::Vec3;
use orbital_rebellion_engine::{
    BarnHangarProfile, FrameModelKind, FrameTuning, FrameVariantCatalog, FrameWeaponKind,
    HeadlessSimulation, LimbSocket, PilotTuning, REPAIR_SCRAP_COST, ReactorKind, SectorScene,
    WeaponCatalog,
};

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(rel)
}

#[test]
fn barn_hangar_scene_loads_and_swapping_parts_updates_effective_stats_immediately() {
    let hangar_scene = SectorScene::load_glb(repo_path("assets/scenes/barn_hangar.glb"))
        .expect("barn_hangar.glb loads");
    assert!(!hangar_scene.frame_spawns.is_empty());

    let variants =
        FrameVariantCatalog::load_ron(repo_path("assets/tuning/frame_variants.ron")).unwrap();
    let frame_tuning = FrameTuning::load_ron(repo_path("assets/tuning/frame.ron")).unwrap();
    let mut profile = BarnHangarProfile::starter(FrameModelKind::RangerCourier, &variants);
    let base_stats = profile.compute_effective_stats(&variants, &frame_tuning);

    let aegis_left = profile
        .salvage_inventory
        .iter()
        .find(|p| p.part.socket == LimbSocket::LeftArm && p.part.origin_kind == FrameModelKind::Aegis)
        .unwrap()
        .id;
    let inv_len_before = profile.salvage_inventory.len();
    profile.swap_socket_from_salvage(aegis_left).unwrap();
    assert_eq!(profile.salvage_inventory.len(), inv_len_before);
    assert!(profile
        .salvage_inventory
        .iter()
        .any(|p| p.part.socket == LimbSocket::LeftArm
            && p.part.origin_kind == FrameModelKind::RangerCourier));

    let after_limb = profile.compute_effective_stats(&variants, &frame_tuning);
    assert!(after_limb.has_offhand_shield);
    assert!(after_limb.shield_damage_multiplier < 0.5);
    assert_ne!(after_limb.total_limb_integrity, base_stats.total_limb_integrity);

    assert!(profile.set_reactor(ReactorKind::OverclockedFoundryCore));
    assert!(profile.set_primary_weapon(FrameWeaponKind::ArbalestLinearCannon));
    assert!(!profile.set_reactor(ReactorKind::SalvagedCrownCapacitor));

    let after_refit = profile.compute_effective_stats(&variants, &frame_tuning);
    assert!(after_refit.dash_speed > base_stats.dash_speed);
    assert!(after_refit.walk_speed > base_stats.walk_speed);
    assert!(after_refit.dash_cooldown < base_stats.dash_cooldown);
    assert!(after_refit.max_core_armor < base_stats.max_core_armor);
    assert_eq!(after_refit.primary_weapon, FrameWeaponKind::ArbalestLinearCannon);
    assert_ne!(after_refit.weapon_dps, base_stats.weapon_dps);

    profile.salvage_scrap = REPAIR_SCRAP_COST - 1;
    profile.active_loadout.socket_mut(LimbSocket::Core).durability = 10.0;
    assert!(!profile.repair_chassis());
    assert_eq!(profile.active_loadout.socket(LimbSocket::Core).durability, 10.0);
    profile.salvage_scrap = REPAIR_SCRAP_COST;
    assert!(profile.repair_chassis());
    assert_eq!(profile.salvage_scrap, 0);
}

#[test]
fn salvage_harvest_is_idempotent_persists_across_ron_restart_and_deploys_into_sector() {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    let pilot_tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let frame_tuning = FrameTuning::load_ron(repo_path("assets/tuning/frame.ron")).unwrap();
    let variants =
        FrameVariantCatalog::load_ron(repo_path("assets/tuning/frame_variants.ron")).unwrap();

    let mut sim = HeadlessSimulation::with_all_catalogs(
        &scene,
        pilot_tuning.clone(),
        WeaponCatalog::default(),
        frame_tuning.clone(),
        variants.clone(),
    );
    let crown_id = sim.spawn_frame(FrameModelKind::Arbalest, Vec3::new(4.0, 0.2, 0.0), 0.0);
    sim.damage_frame_limb(crown_id, LimbSocket::Core, 9999.0);

    let mut profile = BarnHangarProfile::starter(FrameModelKind::Minuteman, &variants);
    let initial_scrap = profile.salvage_scrap;
    let harvested = profile.harvest_combat_salvage(&sim);
    assert!(harvested >= 1);
    assert!(profile.salvage_scrap > initial_scrap);
    assert!(profile.unlocked_reactors.contains(&ReactorKind::SalvagedCrownCapacitor));

    // Repeated harvest against the same Sector state must be idempotent (no duplication/infinite scrap).
    let scrap_after_first = profile.salvage_scrap;
    let inv_after_first = profile.salvage_inventory.len();
    assert_eq!(profile.harvest_combat_salvage(&sim), 0);
    assert_eq!(profile.salvage_scrap, scrap_after_first);
    assert_eq!(profile.salvage_inventory.len(), inv_after_first);

    assert!(profile.set_reactor(ReactorKind::SalvagedCrownCapacitor));
    assert!(profile.set_primary_weapon(FrameWeaponKind::ArbalestLinearCannon));
    let arbalest_right = profile
        .salvage_inventory
        .iter()
        .find(|p| p.part.socket == LimbSocket::RightArm && p.part.origin_kind == FrameModelKind::Arbalest)
        .unwrap()
        .id;
    profile.swap_socket_from_salvage(arbalest_right).unwrap();

    let tmp = std::env::temp_dir().join("orbital_rebellion_test_hangar_profile.ron");
    profile.save_ron(&tmp).expect("save hangar profile");
    let loaded = BarnHangarProfile::load_ron(&tmp).expect("reload hangar profile");
    let _ = std::fs::remove_file(&tmp);
    profile.clear_sector_harvest_log();
    assert_eq!(loaded, profile);

    let mut deploy_sim = HeadlessSimulation::with_all_catalogs(
        &scene,
        pilot_tuning,
        WeaponCatalog::default(),
        frame_tuning.clone(),
        variants.clone(),
    );
    let deploy_id = deploy_sim.frames()[0].id;
    deploy_sim.damage_frame_limb(deploy_id, LimbSocket::Head, 9999.0);
    deploy_sim
        .apply_chassis_loadout(deploy_id, &loaded.active_loadout)
        .expect("deploy loadout onto Frame");

    let expected = loaded.compute_effective_stats(&variants, &frame_tuning);
    let mods = ReactorKind::SalvagedCrownCapacitor.modifiers();
    let deployed = deploy_sim
        .frames()
        .into_iter()
        .find(|f| f.id == deploy_id)
        .unwrap();
    let combat = deploy_sim
        .frame_combat_snapshots()
        .into_iter()
        .find(|c| c.frame_id == deploy_id)
        .unwrap();

    assert!((deployed.max_hull - expected.max_core_armor).abs() < 0.1);
    assert!((deployed.mobility.walk - mods.walk_speed_mult).abs() < 1e-4);
    assert!((deployed.mobility.dash - mods.dash_speed_mult).abs() < 1e-4);
    assert!((deployed.mobility.dash_cooldown - mods.dash_cooldown_mult).abs() < 1e-4);
    assert!(!combat.optics_comms_degraded);
    assert_eq!(combat.limb(LimbSocket::RightArm).origin_kind, FrameModelKind::Arbalest);
    assert_eq!(combat.primary_weapon, Some(FrameWeaponKind::ArbalestLinearCannon));
}

#[test]
fn saves_lazily_create_nested_dir_and_multiplayer_roster_excludes_prototype() {
    let variants =
        FrameVariantCatalog::load_ron(repo_path("assets/tuning/frame_variants.ron")).unwrap();
    for kind in FrameModelKind::ROSTER_ALL {
        assert_ne!(kind, FrameModelKind::Prototype);
        let profile = BarnHangarProfile::starter(kind, &variants);
        assert_ne!(profile.active_loadout.base_kind, FrameModelKind::Prototype);
        assert_eq!(profile.active_loadout.base_kind, kind);
    }

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("orbital_rebellion_lazy_saves_{nanos}"));
    let nested_file = root.join("saves").join("barn_hangar_profile.ron");
    assert!(!root.exists());

    let profile = BarnHangarProfile::starter(FrameModelKind::Minuteman, &variants);
    profile.save_ron(&nested_file).expect("save creates missing saves dir");
    let reloaded = BarnHangarProfile::load_ron(&nested_file).expect("reload saved profile");
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(reloaded.active_loadout.base_kind, FrameModelKind::Minuteman);
    assert_eq!(reloaded.salvage_scrap, profile.salvage_scrap);
}
