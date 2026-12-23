use std::path::PathBuf;

use glam::Vec3;
use orbital_rebellion_engine::{
    ArmSide, BaseRigLineage, FIXED_DT, Faction, FrameCombatEvent, FrameModelKind, FrameRole,
    FrameTuning, FrameVariantCatalog, FrameWeaponKind, HeadlessSimulation, LimbSocket, PilotInput,
    PilotTuning, SectorScene,
};

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(rel)
}

fn load_sim() -> HeadlessSimulation {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    let pilot_tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let frame_tuning = FrameTuning::load_ron(repo_path("assets/tuning/frame.ron")).unwrap();
    let variants =
        FrameVariantCatalog::load_ron(repo_path("assets/tuning/frame_variants.ron")).unwrap();
    HeadlessSimulation::with_frame_tuning(&scene, pilot_tuning, frame_tuning)
        .with_frame_variants(variants)
}

fn settle(sim: &mut HeadlessSimulation, ticks: u32) {
    for _ in 0..ticks {
        sim.step(PilotInput::default(), FIXED_DT);
    }
}

#[test]
fn loads_all_eight_shared_lineage_variants_with_distinct_roles_and_visual_contrast() {
    let catalog =
        FrameVariantCatalog::load_ron(repo_path("assets/tuning/frame_variants.ron")).unwrap();
    assert_eq!(catalog.all().len(), 8);

    let militia: Vec<_> = catalog.by_faction(Faction::ContinentalMilitia).collect();
    let crown: Vec<_> = catalog.by_faction(Faction::OrbitalCrown).collect();
    assert_eq!(militia.len(), 4);
    assert_eq!(crown.len(), 4);

    for kind in FrameModelKind::ROSTER_ALL {
        let spec = catalog.spec(kind);
        assert_eq!(spec.faction, kind.faction());
        assert_eq!(spec.role, kind.role());
        assert!(spec.visual.has_horizontal_visor, "{kind:?} must keep horizontal visor");
        assert_eq!(spec.primary_weapon, FrameWeaponKind::default_for_chassis(kind));
        match kind.faction() {
            Faction::ContinentalMilitia => {
                assert_eq!(kind.base_rig(), BaseRigLineage::MilitiaGen2);
                assert!(spec.visual.rust_weathering > 0.35);
                assert!(spec.visual.exposed_wiring_bundles);
                assert!(spec.visual.welded_patch_plates);
                assert!(!spec.visual.aero_brow_crest);
            }
            Faction::OrbitalCrown => {
                assert_eq!(kind.base_rig(), BaseRigLineage::CrownGen4);
                assert_eq!(spec.visual.rust_weathering, 0.0);
                assert!(!spec.visual.exposed_wiring_bundles);
                assert!(!spec.visual.welded_patch_plates);
                assert!(spec.visual.aero_brow_crest);
            }
        }
    }

    // Distinct role profiles per faction.
    for (assault, recon, breacher, sniper) in [
        (
            FrameModelKind::Minuteman,
            FrameModelKind::RangerCourier,
            FrameModelKind::IronwallSapper,
            FrameModelKind::LonghunterRifleman,
        ),
        (
            FrameModelKind::Vanguard,
            FrameModelKind::Spectre,
            FrameModelKind::Aegis,
            FrameModelKind::Arbalest,
        ),
    ] {
        let a = catalog.spec(assault);
        let r = catalog.spec(recon);
        let b = catalog.spec(breacher);
        let s = catalog.spec(sniper);
        assert_eq!(a.role, FrameRole::Assault);
        assert!(r.walk_speed > a.walk_speed && r.dash_speed > a.dash_speed);
        assert!(b.max_core_armor > a.max_core_armor && b.pauldron_durability > a.pauldron_durability);
        assert!(b.has_offhand_shield);
        assert!(s.primary_weapon.spec().max_range > a.primary_weapon.spec().max_range);
        assert!(s.primary_weapon.spec().damage > a.primary_weapon.spec().damage);
    }

    // Incomplete, NaN, duplicate, and mismatched-faction catalogs must be rejected.
    assert!(FrameVariantCatalog::from_ron_str("(variants: [])").is_err());
    let raw_ron = std::fs::read_to_string(repo_path("assets/tuning/frame_variants.ron")).unwrap();
    assert!(
        FrameVariantCatalog::from_ron_str(&raw_ron.replace("shield_damage_multiplier: 0.50", "shield_damage_multiplier: NaN"))
            .is_err()
    );
    assert!(
        FrameVariantCatalog::from_ron_str(&raw_ron.replace("kind: RangerCourier", "kind: Minuteman"))
            .is_err()
    );
}

#[test]
fn variants_exhibit_distinct_mobility_and_armor_in_headless_simulation() {
    let mut sim = load_sim();
    let recon_id = sim.spawn_frame(FrameModelKind::Spectre, Vec3::new(-4.0, 0.05, 8.0), 0.0);
    let breacher_id =
        sim.spawn_frame(FrameModelKind::IronwallSapper, Vec3::new(4.0, 0.05, 8.0), 0.0);

    let recon = sim.frames().into_iter().find(|f| f.id == recon_id).unwrap();
    let breacher = sim
        .frames()
        .into_iter()
        .find(|f| f.id == breacher_id)
        .unwrap();
    assert!(breacher.max_hull > recon.max_hull);
    assert_eq!(
        sim.frame_combat_snapshot(recon_id).unwrap().primary_weapon,
        Some(FrameWeaponKind::SpectrePulseCarbine)
    );
    assert_eq!(
        sim.frame_combat_snapshot(breacher_id).unwrap().primary_weapon,
        Some(FrameWeaponKind::FoundryBreachCannon)
    );

    // Measure dash displacement over 20 ticks for Spectre vs IronwallSapper.
    let measure_dash = |sim: &mut HeadlessSimulation, frame_id: u32, x: f32| {
        sim.set_pilot_has_core(Some(orbital_rebellion_engine::LanternCoreId(1)));
        sim.set_frame_pose(frame_id, Vec3::new(x, 0.05, 10.0), 0.0);
        sim.set_pilot_pose(Vec3::new(x, 0.05, 12.2), 0.0, 0.0);
        settle(sim, 2);
        sim.step(
            PilotInput {
                interact: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        let start_z = sim.active_frame().unwrap().position.z;
        sim.step(
            PilotInput {
                move_forward: 1.0,
                sprint: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        for _ in 0..19 {
            sim.step(
                PilotInput {
                    move_forward: 1.0,
                    ..PilotInput::default()
                },
                FIXED_DT,
            );
        }
        let dist = (start_z - sim.active_frame().unwrap().position.z).abs();
        sim.step(
            PilotInput {
                eject: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        dist
    };

    let recon_dist = measure_dash(&mut sim, recon_id, -4.0);
    // Extract core from Spectre before testing IronwallSapper.
    let r_pos = sim.frames().into_iter().find(|f| f.id == recon_id).unwrap().position;
    sim.set_pilot_pose(r_pos + Vec3::new(0.0, 0.05, 2.2), 0.0, 0.0);
    settle(&mut sim, 2);
    sim.step(
        PilotInput {
            extract_core: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let breacher_dist = measure_dash(&mut sim, breacher_id, 4.0);
    assert!(
        recon_dist > breacher_dist + 1.5,
        "expected Spectre dash distance ({recon_dist:.2}) to beat IronwallSapper ({breacher_dist:.2})"
    );
}

#[test]
fn severed_limbs_field_graft_across_all_variant_factions_and_roles() {
    let mut sim = load_sim();
    let host_id = sim.spawn_frame(FrameModelKind::RangerCourier, Vec3::new(-4.0, 0.05, 10.0), 0.0);
    let arbalest_id = sim.spawn_frame(FrameModelKind::Arbalest, Vec3::new(-8.0, 0.05, 0.0), 0.0);
    let aegis_id = sim.spawn_frame(FrameModelKind::Aegis, Vec3::new(8.0, 0.05, 0.0), 0.0);

    // Down Arbalest (Crown Sniper) & Aegis (Crown Breacher) to shed salvageable arms.
    sim.damage_frame_limb(arbalest_id, LimbSocket::Core, 1000.0);
    sim.damage_frame_limb(aegis_id, LimbSocket::Core, 1000.0);
    settle(&mut sim, 90);

    // Boot and embark RangerCourier (Militia Recon, starts with NO shield and scatter carbine).
    sim.set_pilot_pose(Vec3::new(-4.0, 0.05, 12.2), 0.0, 0.0);
    settle(&mut sim, 2);
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(!sim.frame_combat_snapshot(host_id).unwrap().has_offhand_shield);

    // Intact RangerCourier arm must reject Field Grafting.
    let _ = sim.drain_frame_combat_events();
    let arb_right = sim
        .severed_debris()
        .into_iter()
        .find(|d| d.origin_kind == FrameModelKind::Arbalest && d.salvageable_arm == Some(ArmSide::Right))
        .unwrap();
    sim.set_frame_pose(host_id, arb_right.position + Vec3::new(1.5, 0.0, 0.0), 0.0);
    sim.step(
        PilotInput {
            graft: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(sim.drain_frame_combat_events().iter().any(|e| matches!(
        e,
        FrameCombatEvent::FieldGraftBlockedIntactArm { frame_id, .. } if *frame_id == host_id
    )));

    // Sever both shoulders on RangerCourier completely, then graft Arbalest right arm + Aegis left shield arm.
    sim.damage_frame_limb(host_id, LimbSocket::RightArm, 300.0);
    sim.damage_frame_limb(host_id, LimbSocket::LeftArm, 300.0);
    assert!(sim.frame_combat_snapshot(host_id).unwrap().limb(LimbSocket::RightArm).severed);
    assert!(sim.frame_combat_snapshot(host_id).unwrap().limb(LimbSocket::LeftArm).severed);

    for (donor, side) in [
        (FrameModelKind::Arbalest, ArmSide::Right),
        (FrameModelKind::Aegis, ArmSide::Left),
    ] {
        let deb = sim
            .severed_debris()
            .into_iter()
            .find(|d| d.origin_kind == donor && d.salvageable_arm == Some(side))
            .unwrap_or_else(|| panic!("expected severed {donor:?} {side:?} debris"));
        sim.set_frame_pose(host_id, deb.position, 0.0);
        for _ in 0..95 {
            sim.step(
                PilotInput {
                    graft: true,
                    ..PilotInput::default()
                },
                FIXED_DT,
            );
        }
        sim.step(PilotInput::default(), FIXED_DT);
    }

    let host_combat = sim.frame_combat_snapshot(host_id).unwrap();
    assert!(!host_combat.limb(LimbSocket::RightArm).severed);
    assert!(!host_combat.limb(LimbSocket::LeftArm).severed);
    assert_eq!(host_combat.limb(LimbSocket::RightArm).origin_kind, FrameModelKind::Arbalest);
    assert_eq!(host_combat.primary_weapon, Some(FrameWeaponKind::ArbalestLinearCannon));
    assert_eq!(host_combat.limb(LimbSocket::LeftArm).origin_kind, FrameModelKind::Aegis);
    assert!(host_combat.has_offhand_shield);

    // Raising the grafted Aegis Breacher shield applies Aegis's 0.32x mitigation multiplier.
    sim.step(
        PilotInput {
            shield_block: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let core_before = sim.frames().into_iter().find(|f| f.id == host_id).unwrap().hull;
    sim.damage_frame_limb(host_id, LimbSocket::Core, 100.0);
    let core_after = sim.frames().into_iter().find(|f| f.id == host_id).unwrap().hull;
    assert!(
        ((core_before - core_after) - 32.0).abs() < 0.25,
        "expected grafted Aegis shield to mitigate 100 dmg -> 32 dmg, got {}",
        core_before - core_after
    );
}
