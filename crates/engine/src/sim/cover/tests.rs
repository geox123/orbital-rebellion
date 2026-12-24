use super::*;
use crate::DualScaleNavMaps;
use glam::vec3;
use std::path::Path;

fn sector(name: &str) -> (SectorScene, HeadlessSimulation) {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = SectorScene::load_glb(assets.join(format!("scenes/{name}.glb"))).unwrap();
    let pilot = PilotTuning::load_ron(assets.join("tuning/pilot.ron")).unwrap();
    let maps = DualScaleNavMaps::load_files(
        assets.join(format!("nav/{name}_pilot.nav")),
        assets.join(format!("nav/{name}_frame.nav")),
    )
    .unwrap();
    let sim = HeadlessSimulation::new(&scene, pilot).with_nav_maps(maps);
    assert_eq!(sim.frames[0].kind, FrameModelKind::Minuteman);
    (scene, sim)
}

fn embark(sim: &mut HeadlessSimulation) {
    sim.step(
        PilotInput {
            interact: true,
            ..Default::default()
        },
        FIXED_DT,
    );
    let frame = sim.active_frame().expect("Ironwall within reach");
    assert_eq!(frame.kind, FrameModelKind::IronwallSapper);
    assert_eq!(
        sim.frame_combat_snapshot(frame.id).unwrap().primary_weapon,
        Some(FrameWeaponKind::FoundryBreachCannon)
    );
}

fn stage(sim: &mut HeadlessSimulation, start: Vec3) {
    let id = sim
        .frames
        .iter()
        .find(|f| f.kind == FrameModelKind::IronwallSapper)
        .unwrap()
        .id;
    sim.set_frame_pose(id, start, 0.);
    sim.set_pilot_pose(start + vec3(2.3, 0.05, 0.), 0., 0.);
    embark(sim);
}

fn fire(sim: &mut HeadlessSimulation, target: Vec3) {
    let frame = sim.active_frame().unwrap();
    let cam = sim
        .compute_frame_camera(frame.id, 0., 0., CameraMode::FirstPersonCockpit)
        .unwrap();
    let delta = target - cam.position;
    sim.sync_pilot_pose_keep_state(frame.position, 0., delta.normalize().y.asin());
    sim.step(
        PilotInput {
            fire: true,
            toggle_camera: true,
            ..Default::default()
        },
        FIXED_DT,
    );
}

fn forward(sim: &mut HeadlessSimulation, ticks: usize) {
    for _ in 0..ticks {
        sim.step(
            PilotInput {
                move_forward: 1.,
                ..Default::default()
            },
            FIXED_DT,
        );
    }
}

#[test]
fn pilot_walks_from_courtyard_spawn_boards_the_sapper_and_breaches_without_boost() {
    let (scene, mut sim) = sector("colonial_courtyard");
    for _ in 0..52 {
        sim.step(
            PilotInput {
                move_forward: -1.,
                ..Default::default()
            },
            FIXED_DT,
        );
    }
    for _ in 0..70 {
        sim.step(
            PilotInput {
                move_right: 1.,
                ..Default::default()
            },
            FIXED_DT,
        );
    }
    embark(&mut sim);
    assert_eq!(sim.time_to_breach(), None);
    forward(&mut sim, 24);
    assert!(sim.broken_cover().is_empty());
    assert!((0.13..0.22).contains(&sim.time_to_breach().unwrap()));
    forward(&mut sim, 25);
    let [house] = sim.broken_cover() else {
        panic!("unexpected collapse {:?}", sim.broken_cover())
    };
    assert_eq!(house.name, "BreachHouseFront");
    assert_eq!(sim.time_to_breach(), None);
    assert!(
        (house.impact.z - 13.25).abs() < 0.1,
        "impact {:?}",
        house.impact
    );
    assert!(house.direction.dot(Vec3::NEG_Z) > 0.99);
    forward(&mut sim, 55);
    let parts: Vec<_> = sim.broken_cover().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        parts,
        ["BreachHouseFront", "BreachHouseBack", "BreachHouseRoof"]
    );
    assert!(sim.broken_cover()[0].age > sim.broken_cover()[1].age);
    assert_eq!(sim.broken_cover()[1].age, sim.broken_cover()[2].age);
    assert!(sim.active_frame().unwrap().position.z < 9.);
    assert_eq!(sim.grapple_anchors.len(), scene.grapple_anchors.len());
    sim.reload_scene(&scene);
    assert!(sim.broken_cover().is_empty());
    assert!(
        sim.cover
            .intact
            .iter()
            .any(|(_, c)| c.name == "BreachHouseFront")
    );
}

#[test]
fn bridge_collapse_exposes_the_creek_and_reopens_the_direct_route() {
    let (mut scene, mut sim) = sector("concord_valley");
    // One soldier on the bridge makes the reaction and return to orders observable.
    let mut soldier = scene
        .unit_spawners
        .iter()
        .find(|s| s.unit == SpawnerUnitKind::Infantry)
        .unwrap()
        .clone();
    soldier.position = vec3(-36., 0.44, 0.);
    scene.unit_spawners = vec![soldier];
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    let (west, east) = (vec3(-52., 0.05, 0.), vec3(-20., 0., 0.));
    let (south, north) = (vec3(-36., 0.05, 14.), vec3(-36., 0., -14.));
    assert!(sim.frame_path(south, north).len() > 1);
    let partner_id = sim.spawn_frame(FrameModelKind::Minuteman, west, 0.);
    sim.move_autonomous_frame(partner_id, east, FIXED_DT);
    assert!(sim.autonomous_routes[&partner_id].path.len() > 1);
    stage(&mut sim, south);
    fire(&mut sim, vec3(-36., 3.2, 5.));
    let shot = sim.drain_events().into_iter().find_map(|ev| match ev {
        CombatEvent::WeaponFired {
            origin,
            muzzle,
            end,
            contact: Some(ShotContact::Scenery { collider, normal }),
            hit_target: true,
            ..
        } => Some((origin, muzzle, end, collider, normal)),
        _ => None,
    });
    let (origin, muzzle, end, collider, normal) = shot.expect("contact before collapse");
    let pieces = sim.broken_cover();
    assert_eq!(pieces.len(), 4, "first trace {:?}", sim.active_tracers());
    assert_eq!(pieces[0].name, "BridgeWallSouth1");
    assert_eq!(scene.colliders[collider].name, pieces[0].name);
    assert!(normal.dot(pieces[0].direction) < 0.);
    assert_eq!(origin, muzzle);
    assert_eq!(end, pieces[0].impact);
    assert!(
        sim.active_tracers()
            .iter()
            .any(|t| t.start == muzzle && t.end == end)
    );
    assert!(pieces.iter().any(|p| p.name == "BridgeDeck1"));
    assert!(pieces.iter().all(|p| p.name.ends_with('1')));
    assert!(
        pieces
            .iter()
            .all(|p| p.impact == pieces[0].impact && p.direction == pieces[0].direction)
    );
    assert!((pieces[0].impact.z - 5.25).abs() < 0.1);
    assert!(sim.autonomous_routes.is_empty());
    assert_eq!(sim.frame_path(south, north), vec![north]);
    assert!(
        sim.frame_path(west, east).len() > 1,
        "both ends should still block"
    );
    for _ in 0..55 {
        sim.step(PilotInput::default(), FIXED_DT);
    }
    let bot = &sim.skirmish.as_ref().unwrap().infantry[0];
    assert!(
        bot.snap.position.y < -0.2 && bot.snap.position.y > -0.6,
        "{}",
        bot.snap.position
    );
    assert!((bot.snap.position - vec3(-36., 0., 0.)).length() > 2.5);
    forward(&mut sim, 150);
    let pos = sim.active_frame().unwrap().position;
    assert!(pos.z < 1. && pos.y < -0.3, "creek crossing {pos}");
    assert!(sim.skirmish.as_ref().unwrap().infantry[0].scatter.is_none());
    assert!(sim.skirmish.as_ref().unwrap().infantry[0].snap.position.x > -35.);
}

#[test]
fn foundry_falls_by_section_and_loses_only_attached_grapple_points() {
    for (x, z, target, section, count) in [
        (-8., 21., 12., "FoundrySouthWallWest", 1),
        (8., 21., 12., "FoundrySouthWallEast", 1),
        (0., -1., -12., "FoundryNorthBay2", 2),
        (13.5, -1., -9.5, "FoundryChimney", 1),
    ] {
        let (scene, mut sim) = sector("concord_valley");
        stage(&mut sim, vec3(x, 0.2, z));
        fire(&mut sim, vec3(x, 6., target));
        assert_eq!(
            sim.broken_cover().len(),
            count,
            "expected {section} {:?}",
            sim.active_tracers()
        );
        assert_eq!(sim.broken_cover()[0].name, section);
        for (piece, anchor) in [
            ("FoundryChimney", "Anchor_MillChimney"),
            ("FoundryBalcony", "Anchor_MillBalcony"),
        ] {
            assert_ne!(
                sim.grapple_anchors.iter().any(|a| a.name == anchor),
                sim.broken_cover().iter().any(|p| p.name == piece)
            );
        }
        sim.reload_scene(&scene);
        assert_eq!(sim.grapple_anchors.len(), 2);
    }
}

#[test]
fn multiplayer_keeps_the_bridge_solid_for_both_cannon_and_contact() {
    let (scene, mut sim) = sector("concord_valley");
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    sim.set_extra_pilots(&[]);
    stage(&mut sim, vec3(-36., 0.05, 14.));
    fire(&mut sim, vec3(-36., 3.2, 5.));
    forward(&mut sim, 130);
    assert_eq!(sim.time_to_breach(), None);
    assert!(sim.broken_cover().is_empty());
    assert!(sim.active_frame().unwrap().position.z > 6.);
}

#[test]
fn concord_ironwall_is_reachable_from_spawn_and_can_ram_the_bridge() {
    let (scene, mut sim) = sector("concord_valley");
    sim.enable_skirmish(&scene, SkirmishConfig::default());
    for _ in 0..75 {
        sim.step(
            PilotInput {
                move_forward: 1.,
                move_right: -1.,
                ..Default::default()
            },
            FIXED_DT,
        );
    }
    embark(&mut sim);
    forward(&mut sim, 200);
    assert_eq!(sim.broken_cover().len(), 8);
    assert!(sim.broken_cover()[0].name.ends_with('0'));
    assert!(sim.broken_cover().iter().all(|p| !p.name.ends_with('2')));
}

#[test]
fn ironwall_boost_breaches_the_first_solid_at_the_predicted_contact() {
    for (start, run, dash, name, count) in [
        (vec3(9., 0.055, 18.), 23, 48, "BreachHouseFront", 3),
        (vec3(-36., 0.1, 14.), 3, 65, "BridgeRoof1", 4),
        (vec3(9.7, 0.25, -1.3), 0, 76, "FoundryNorthBay4", 1),
    ] {
        let courtyard = name == "BreachHouseFront";
        let (scene, mut sim) = sector(if courtyard {
            "colonial_courtyard"
        } else {
            "concord_valley"
        });
        if !courtyard {
            sim.enable_skirmish(&scene, SkirmishConfig::default());
        }
        stage(&mut sim, start);
        for _ in 0..26 {
            sim.step(PilotInput::default(), FIXED_DT);
        }
        let mut predicted = None;
        for tick in 0..=dash + 60 {
            sim.step(
                PilotInput {
                    move_forward: if tick >= run { 1. } else { 0. },
                    sprint: tick == dash,
                    ..Default::default()
                },
                FIXED_DT,
            );
            if tick == dash {
                predicted = sim.time_to_breach();
            }
            if let Some(first) = sim.broken_cover().first()
                && first.age == 0.
            {
                assert!(tick > dash, "{name} hit early on tick {tick}");
                assert_eq!(first.name, name);
                let expected = (tick - dash - 1) as f32 * FIXED_DT;
                assert!((predicted.unwrap() - expected).abs() < 2. * FIXED_DT);
            }
        }
        assert_eq!(
            sim.broken_cover().len(),
            count,
            "{name} removed adjacent masonry"
        );
    }
}

#[test]
fn rail_hits_must_be_consecutive_and_local_to_one_bay() {
    let (_, mut sim) = sector("concord_valley");
    let shot = |sim: &mut HeadlessSimulation, x| {
        let muzzle = vec3(x, 5., -4.);
        let trace = sim.trace_combat_targets(muzzle, Vec3::NEG_Z, 8., None);
        assert!(sim.frame_shot_breaks_cover(
            trace.scenery.unwrap().0,
            muzzle + Vec3::NEG_Z * trace.distance,
            Vec3::NEG_Z,
            FrameWeaponKind::FrameRailMusket
        ));
    };
    for x in [-4.4, -4.4, 4.4, -4.4, -4.4] {
        shot(&mut sim, x);
    }
    assert!(sim.broken_cover().is_empty());
    shot(&mut sim, -4.4);
    assert_eq!(sim.broken_cover()[0].name, "FoundryNorthBay1");
    assert_eq!(sim.broken_cover().len(), 1);
    for _ in 0..3 {
        shot(&mut sim, 4.4);
    }
    assert_eq!(sim.broken_cover()[1].name, "FoundryNorthBay3");
    assert_eq!(sim.broken_cover()[2].name, "FoundryBalcony");
    assert_eq!(sim.broken_cover().len(), 3);
    assert_eq!(sim.grapple_anchors.len(), 1);
    assert_eq!(sim.grapple_anchors[0].name, "Anchor_MillChimney");
}

#[test]
fn glancing_contact_slides_but_real_clearance_failure_opens_the_next_bay() {
    let (scene, mut sim) = sector("concord_valley");
    for (x, count) in [(0.74, 1), (1.81, 2)] {
        sim.reload_scene(&scene);
        // Approach from the field. The right shoulder grazes or squarely
        // catches the next bay depending on its overlap with the opening.
        let id = sim
            .frames
            .iter()
            .find(|f| f.kind == FrameModelKind::IronwallSapper)
            .unwrap()
            .id;
        let start = vec3(x, 0.1, -20.);
        sim.set_frame_pose(id, start, std::f32::consts::PI);
        sim.set_pilot_pose(start + Vec3::X * 2., 0., 0.);
        embark(&mut sim);
        forward(&mut sim, 93);
        assert!(sim.active_frame().unwrap().position.z > -12.);
        let bays: Vec<_> = sim
            .broken_cover()
            .iter()
            .filter(|p| p.name.starts_with("FoundryNorthBay"))
            .collect();
        assert_eq!(bays.len(), count, "{bays:?}");
        assert_eq!(bays[0].name, "FoundryNorthBay2");
    }
}
