use std::path::PathBuf;

use glam::Vec3;
use orbital_rebellion_engine::{
    CombatEvent, FIXED_DT, HeadlessSimulation, PilotInput, PilotTuning, SectorScene, ShotContact,
    WeaponCatalog, WeaponKind,
};

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(rel)
}

fn load_combat_sim() -> HeadlessSimulation {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    let tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let weapons = WeaponCatalog::load_ron(repo_path("assets/tuning/weapons.ron")).unwrap();
    HeadlessSimulation::with_weapons(&scene, tuning, weapons)
}

fn settle(sim: &mut HeadlessSimulation, ticks: u32) {
    for _ in 0..ticks {
        sim.step(PilotInput::default(), FIXED_DT);
    }
}

#[test]
fn rifle_fires_hitscan_depletes_magazine_applies_recoil_and_reloads() {
    let mut sim = load_combat_sim();
    settle(&mut sim, 10);

    let initial = sim.snapshot();
    assert_eq!(initial.weapon.kind, WeaponKind::M76MinutemanRifle);
    assert_eq!(initial.weapon.ammo_in_mag, 28);
    assert_eq!(initial.weapon.reserve_ammo, 112);

    // Fire 1 shot.
    sim.step(
        PilotInput {
            fire: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let after_shot = sim.snapshot();
    assert_eq!(after_shot.weapon.ammo_in_mag, 27);
    assert!(
        after_shot.recoil_pitch_offset > 0.0,
        "expected upward recoil pitch kick after firing"
    );
    assert!(
        after_shot.weapon.recoil_kick > 0.0,
        "expected viewmodel recoil kickback after firing"
    );
    assert_eq!(sim.active_tracers().len(), 1);
    let events = sim.drain_events();
    assert!(events.iter().any(|e| matches!(
        e,
        CombatEvent::WeaponFired {
            weapon: WeaponKind::M76MinutemanRifle,
            ..
        }
    )));

    // Hold fire until magazine empties (27 more rounds * ~0.11s -> plenty of ticks).
    for _ in 0..260 {
        sim.step(
            PilotInput {
                fire: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        if sim.snapshot().weapon.ammo_in_mag == 0 {
            break;
        }
    }
    assert_eq!(sim.snapshot().weapon.ammo_in_mag, 0);

    // One more trigger pull on empty mag starts auto-reload.
    let _ = sim.drain_events();
    sim.step(
        PilotInput {
            fire: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(sim.snapshot().weapon.reload_remaining > 0.0);
    assert!(sim.drain_events().iter().any(|e| matches!(
        e,
        CombatEvent::ReloadStarted {
            weapon: WeaponKind::M76MinutemanRifle
        }
    )));

    // Step through full reload duration (1.55s -> 100 ticks at 60 Hz).
    for _ in 0..100 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let reloaded = sim.snapshot();
    assert_eq!(reloaded.weapon.ammo_in_mag, 28);
    assert_eq!(reloaded.weapon.reserve_ammo, 84);
    assert_eq!(reloaded.weapon.reload_remaining, 0.0);
    assert!(sim.drain_events().iter().any(|e| matches!(
        e,
        CombatEvent::ReloadCompleted {
            weapon: WeaponKind::M76MinutemanRifle,
            ammo_in_mag: 28,
            reserve_ammo: 84,
        }
    )));

    // Fire 3 more rounds, then manually reload.
    for _ in 0..30 {
        sim.step(
            PilotInput {
                fire: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        if sim.snapshot().weapon.ammo_in_mag == 25 {
            break;
        }
    }
    assert_eq!(sim.snapshot().weapon.ammo_in_mag, 25);
    sim.step(
        PilotInput {
            reload: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    for _ in 0..100 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    assert_eq!(sim.snapshot().weapon.ammo_in_mag, 28);
    assert_eq!(sim.snapshot().weapon.reserve_ammo, 81);
}

fn aim_pitch(from: Vec3, to: Vec3) -> f32 {
    let dir = (to - from).normalize();
    dir.y.clamp(-0.99, 0.99).asin()
}

#[test]
fn pilot_shots_preserve_the_eye_ray_and_distinguish_stone_from_open_sky() {
    let scene = SectorScene::load_glb(repo_path("assets/scenes/colonial_courtyard.glb")).unwrap();
    let tuning = PilotTuning::load_ron(repo_path("assets/tuning/pilot.ron")).unwrap();
    let mut sim = HeadlessSimulation::new(&scene, tuning);
    for pitch in [-0.22, 1.45] {
        sim.set_pilot_pose(Vec3::new(-7.8, 0.05, 1.5), 0., pitch);
        settle(&mut sim, 12);
        sim.step(
            PilotInput {
                fire: true,
                ..Default::default()
            },
            FIXED_DT,
        );
        let CombatEvent::WeaponFired {
            origin,
            muzzle,
            end,
            hit_target,
            contact,
            ..
        } = sim.drain_events().pop().unwrap()
        else {
            panic!("missing Pilot shot");
        };
        let tracer = sim.active_tracers().last().unwrap();
        assert_eq!((muzzle, end), (tracer.start, tracer.end));
        assert!(origin.distance(muzzle) > 0.5);
        assert!(!hit_target);
        if pitch < 0. {
            let Some(ShotContact::Scenery { collider, normal }) = contact else {
                panic!("missing stone contact");
            };
            assert_eq!(scene.colliders[collider].name, "CoverWallWest");
            assert!(normal.dot(Vec3::Z) > 0.999);
            assert!((end.z + 2.075).abs() < 0.001);
        } else {
            assert_eq!(contact, None);
        }
    }
}

#[test]
fn pilot_shots_report_only_the_shield_that_mitigated_the_hit() {
    let mut sim = load_combat_sim();
    let frame = sim.frames()[0];
    sim.set_frame_pose(frame.id, frame.position, std::f32::consts::PI);
    let start = frame.position + Vec3::new(0., 2.7, 5.);
    for (raised, expected) in [(false, ShotContact::Armor), (true, ShotContact::Shield)] {
        settle(&mut sim, 12);
        sim.set_pilot_pose(start, 0., 0.);
        sim.set_frame_shield_raised(frame.id, raised);
        sim.step(
            PilotInput {
                fire: true,
                ..Default::default()
            },
            FIXED_DT,
        );
        assert!(sim.drain_events().iter().any(|event| matches!(
            event,
            CombatEvent::WeaponFired { contact: Some(kind), hit_target: true, .. }
                if *kind == expected
        )));
    }
}

#[test]
fn armored_dummies_take_damage_blocked_by_walls_and_emit_destroyed_event() {
    let mut sim = load_combat_sim();
    assert_eq!(sim.dummies().len(), 3, "expected 3 armored courtyard dummies");

    // 1. Stone cover wall (CoverWallWest, z=-2.5, top y=1.33m) must block low shots aimed at TargetDummy_WestCover.
    let west_dummy_pos = sim
        .dummies()
        .into_iter()
        .find(|d| d.name == "TargetDummy_WestCover")
        .expect("TargetDummy_WestCover exists")
        .position;
    let blocked_start = Vec3::new(-7.8, 0.05, 1.5);
    let pitch_blocked = aim_pitch(blocked_start + Vec3::Y * 1.65, west_dummy_pos + Vec3::Y * 0.65);
    sim.set_pilot_pose(blocked_start, 0.0, pitch_blocked);
    settle(&mut sim, 10);
    // Crouch/slide or just verify low shot intersects stone wall between z=1.5 and z=-6.0 (at z=-2.5, y ≈ 1.15 < 1.33).
    sim.step(
        PilotInput {
            fire: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let west_after = sim
        .dummies()
        .into_iter()
        .find(|d| d.name == "TargetDummy_WestCover")
        .unwrap();
    assert_eq!(
        west_after.health, 120.0,
        "expected CoverWallWest to block shot aimed at TargetDummy_WestCover"
    );
    assert!(sim.drain_events().iter().any(|event| matches!(
        event,
        CombatEvent::WeaponFired {
            contact: Some(ShotContact::Scenery { .. }),
            hit_target: false,
            ..
        }
    )));

    // 2. Clear sightline to TargetDummy_WellNorth (100 HP; M76 deals 24 dmg -> 5 shots destroy).
    let north_dummy = sim
        .dummies()
        .into_iter()
        .find(|d| d.name == "TargetDummy_WellNorth")
        .expect("TargetDummy_WellNorth exists");
    let clear_start = Vec3::new(0.0, 0.05, -2.5);
    let torso = north_dummy.position + Vec3::Y * 0.95;
    let mut damaged_events = 0;
    let mut destroyed_events = 0;
    for _ in 0..5 {
        let p = aim_pitch(clear_start + Vec3::Y * 1.65, torso);
        sim.set_pilot_pose(clear_start, 0.0, p);
        settle(&mut sim, 10);
        // Wait out fire cooldown while keeping aim exact.
        for _ in 0..10 {
            sim.step(PilotInput::default(), FIXED_DT);
        }
        sim.step(
            PilotInput {
                fire: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        for ev in sim.drain_events() {
            match ev {
                CombatEvent::WeaponFired { contact, .. } => {
                    assert_eq!(contact, Some(ShotContact::Dummy));
                }
                CombatEvent::DummyDamaged { dummy_id, .. } if dummy_id == north_dummy.id => {
                    damaged_events += 1;
                }
                CombatEvent::DummyDestroyed { dummy_id, .. } if dummy_id == north_dummy.id => {
                    destroyed_events += 1;
                }
                _ => {}
            }
        }
    }
    assert_eq!(damaged_events, 5, "expected 5 DummyDamaged events");
    assert_eq!(destroyed_events, 1, "expected exactly 1 DummyDestroyed event");
    let dead = sim
        .dummies()
        .into_iter()
        .find(|d| d.id == north_dummy.id)
        .unwrap();
    assert!(dead.destroyed);
    assert_eq!(dead.health, 0.0);

    // Firing one more shot at the destroyed dummy must not emit a duplicate DummyDestroyed.
    for _ in 0..10 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let p = aim_pitch(clear_start + Vec3::Y * 1.65, torso);
    sim.set_pilot_pose(clear_start, 0.0, p);
    settle(&mut sim, 5);
    sim.step(
        PilotInput {
            fire: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert!(
        !sim.drain_events()
            .iter()
            .any(|e| matches!(e, CombatEvent::DummyDestroyed { .. })),
        "destroyed dummy must not emit duplicate DummyDestroyed events"
    );
}

#[test]
fn pilot_picks_up_dropped_weapon_swaps_immediately_and_fires_it() {
    let mut sim = load_combat_sim();
    let pickups = sim.dropped_weapons();
    assert!(pickups.iter().any(|p| p.kind == WeaponKind::CrownCoilCarbine));
    assert!(pickups.iter().any(|p| p.kind == WeaponKind::PilotRailMusket));

    // Fire 3 shots from M76MinutemanRifle aimed away from dummies so dropped rifle carries mag state (25).
    sim.set_pilot_pose(Vec3::new(0.0, 0.05, 12.0), std::f32::consts::PI, 0.0);
    settle(&mut sim, 5);
    for _ in 0..30 {
        sim.step(
            PilotInput {
                fire: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
        if sim.snapshot().weapon.ammo_in_mag == 25 {
            break;
        }
    }
    assert_eq!(sim.snapshot().weapon.ammo_in_mag, 25);

    // Move next to Pickup_RailMusket at (2.4, 0.25, 8.5) and swap via interact.
    let rail_pos = sim
        .dropped_weapons()
        .into_iter()
        .find(|p| p.kind == WeaponKind::PilotRailMusket)
        .unwrap()
        .position;
    sim.set_pilot_pose(Vec3::new(rail_pos.x, 0.05, rail_pos.z + 0.4), 0.0, 0.0);
    settle(&mut sim, 10);
    let nearby = sim
        .nearby_weapon_pickup()
        .expect("expected PilotRailMusket within interact range");
    assert_eq!(nearby.kind, WeaponKind::PilotRailMusket);

    let _ = sim.drain_events();
    sim.step(
        PilotInput {
            interact: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    let events = sim.drain_events();
    assert!(events.iter().any(|e| matches!(
        e,
        CombatEvent::WeaponPickedUp {
            equipped: WeaponKind::PilotRailMusket,
            dropped: WeaponKind::M76MinutemanRifle,
        }
    )));
    let equipped = sim.snapshot().weapon;
    assert_eq!(equipped.kind, WeaponKind::PilotRailMusket);
    assert_eq!(equipped.ammo_in_mag, 6);
    assert_eq!(equipped.reserve_ammo, 24);
    assert_eq!(equipped.reload_remaining, 0.0);

    let dropped_rifle = sim
        .dropped_weapons()
        .into_iter()
        .find(|p| p.kind == WeaponKind::M76MinutemanRifle)
        .expect("previous M76MinutemanRifle should be dropped on the ground");
    assert_eq!(dropped_rifle.ammo_in_mag, 25);

    // Aim at TargetDummy_WellNorth and fire immediately with PilotRailMusket (65 damage, semi-auto).
    let north_dummy = sim
        .dummies()
        .into_iter()
        .find(|d| d.name == "TargetDummy_WellNorth")
        .unwrap();
    let clear_start = Vec3::new(0.0, 0.05, -2.5);
    let p = aim_pitch(clear_start + Vec3::Y * 1.65, north_dummy.position + Vec3::Y * 0.95);
    sim.set_pilot_pose(clear_start, 0.0, p);
    settle(&mut sim, 5);
    sim.step(
        PilotInput {
            fire: true,
            ..PilotInput::default()
        },
        FIXED_DT,
    );
    assert_eq!(sim.snapshot().weapon.ammo_in_mag, 5);
    let after_rail = sim
        .dummies()
        .into_iter()
        .find(|d| d.id == north_dummy.id)
        .unwrap();
    assert!(
        (after_rail.health - 35.0).abs() < 1e-3,
        "expected PilotRailMusket to deal 65 dmg (100 -> 35), got {}",
        after_rail.health
    );

    // Semi-auto: holding fire continuously past cooldown must not fire a second round without releasing.
    for _ in 0..45 {
        sim.step(
            PilotInput {
                fire: true,
                ..PilotInput::default()
            },
            FIXED_DT,
        );
    }
    assert_eq!(
        sim.snapshot().weapon.ammo_in_mag,
        5,
        "semi-auto PilotRailMusket must require releasing trigger between shots"
    );
}
