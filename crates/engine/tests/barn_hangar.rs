use std::path::PathBuf;

use glam::Vec3;
use orbital_rebellion_engine::{
    BarnHangarProfile, FrameModelKind, FrameTuning, FrameVariantCatalog, FrameWeaponKind,
    HeadlessSimulation, LimbSocket, PilotTuning, ReactorKind, SectorScene, WeaponCatalog,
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
    assert!(
        !hangar_scene.frame_spawns.is_empty(),
        "barn hangar must frame a 7m Chassis inspection pad"
    );

    let variants =
        FrameVariantCatalog::load_ron(repo_path("assets/tuning/frame_variants.ron")).unwrap();
    let frame_tuning = FrameTuning::load_ron(repo_path("assets/tuning/frame.ron")).unwrap();
    let mut profile = BarnHangarProfile::starter(FrameModelKind::RangerCourier, &variants);
    let base_stats = profile.compute_effective_stats(&variants, &frame_tuning);

    // Swap in salvaged Aegis LeftArm -> grants heavy Breacher offhand shield mitigation!
    let aegis_left = profile
        .salvage_inventory
        .iter()
        .find(|p| p.socket == LimbSocket::LeftArm && p.origin_kind == FrameModelKind::Aegis)
        .unwrap()
        .id;
    profile.swap_socket_from_salvage(aegis_left).unwrap();
    let after_limb = profile.compute_effective_stats(&variants, &frame_tuning);
    assert!(after_limb.has_offhand_shield);
    assert!(after_limb.shield_damage_multiplier < 0.5);
    assert_ne!(after_limb.total_limb_integrity, base_stats.total_limb_integrity);

    // Swap reactor & primary weapon -> updates speed, armor, cooldown, and weapon DPS immediately.
    profile.set_reactor(ReactorKind::OverclockedFoundryCore);
    profile.set_primary_weapon(FrameWeaponKind::ArbalestLinearCannon);
    let after_refit = profile.compute_effective_stats(&variants, &frame_tuning);
    assert!(after_refit.dash_speed > base_stats.dash_speed);
    assert!(after_refit.walk_speed > base_stats.walk_speed);
    assert!(after_refit.dash_cooldown < base_stats.dash_cooldown);
    assert!(after_refit.max_core_armor < base_stats.max_core_armor);
    assert_eq!(after_refit.primary_weapon, FrameWeaponKind::ArbalestLinearCannon);
    assert_ne!(after_refit.weapon_dps, base_stats.weapon_dps);
}

#[test]
fn salvage_harvest_persists_across_ron_restart_and_deploys_into_sector() {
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
    // Down an Orbital Crown Frame so its surviving arms drop as salvageable debris.
    let crown_id = sim.spawn_frame(FrameModelKind::Arbalest, Vec3::new(4.0, 0.2, 0.0), 0.0);
    sim.damage_frame_limb(crown_id, LimbSocket::Core, 9999.0);

    let mut profile = BarnHangarProfile::starter(FrameModelKind::Minuteman, &variants);
    let initial_scrap = profile.salvage_scrap;
    let harvested = profile.harvest_combat_salvage(&sim);
    assert!(harvested >= 1, "expected harvested salvage arms from downed Frame");
    assert!(profile.salvage_scrap > initial_scrap);

    profile.set_reactor(ReactorKind::SalvagedCrownCapacitor);
    profile.set_primary_weapon(FrameWeaponKind::ArbalestLinearCannon);
    let arbalest_right = profile
        .salvage_inventory
        .iter()
        .find(|p| p.socket == LimbSocket::RightArm && p.origin_kind == FrameModelKind::Arbalest)
        .unwrap()
        .id;
    profile.swap_socket_from_salvage(arbalest_right).unwrap();

    // Round-trip save/load to disk simulating restart.
    let tmp = std::env::temp_dir().join("orbital_rebellion_test_hangar_profile.ron");
    profile.save_ron(&tmp).expect("save hangar profile");
    let loaded = BarnHangarProfile::load_ron(&tmp).expect("reload hangar profile");
    let _ = std::fs::remove_file(&tmp);
    assert_eq!(loaded, profile);

    // Deploy reloaded loadout straight into a fresh Sector simulation.
    let mut deploy_sim = HeadlessSimulation::with_all_catalogs(
        &scene,
        pilot_tuning,
        WeaponCatalog::default(),
        frame_tuning.clone(),
        variants.clone(),
    );
    let deploy_id = deploy_sim.frames()[0].id;
    deploy_sim
        .apply_chassis_loadout(deploy_id, &loaded.active_loadout)
        .expect("deploy loadout onto Frame");

    let expected = loaded.compute_effective_stats(&variants, &frame_tuning);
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
    assert_eq!(combat.limb(LimbSocket::RightArm).origin_kind, FrameModelKind::Arbalest);
    assert_eq!(combat.primary_weapon, Some(FrameWeaponKind::ArbalestLinearCannon));
}
